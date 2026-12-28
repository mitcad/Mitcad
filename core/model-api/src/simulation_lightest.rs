// SPDX-License-Identifier: MIT
//! The search for the lightest shape or print in the API (mitcad#6645):
//! what `simulation_results` says of it, for a topology study and for an
//! optimised infill alike, where a running one is, and its part of the
//! report.

use std::fmt::Write as _;

use serde_json::{Value, json};

use mitcad_fea::topology::lightest::{
    Found, Lightest, LightestEnd, MAX_ROUNDS, NOT_SETTLED, PRINT_ESTIMATE,
};
use mitcad_model::simulation::topology::{LightestStep, TopologyLive};

use super::simulation_report::{Unit, Units, escape, number, table};

/// What a search found. `print`: of a print, whose amounts are masses in g;
/// else of a shape, whose volumes `mass` turns into kg. `messages` say it in
/// words, each with its `id`, its `level` (`success`, `information` or
/// `warning`) and, where it is of a place, `at`.
pub(super) fn lightest_json(
    found: &Lightest,
    print: bool,
    mass: &dyn Fn(f64) -> Option<f64>,
) -> Value {
    let wanted = &found.wanted;
    let of = |f: &Found| {
        json!({
            "mass": mass(f.amount),
            "safety_factor": f.lowest(),
            "material_safety": print.then_some(f.factor),
            "layer_safety": f.layer_factor,
            "kept_safety_factor": f.kept_factor,
            "displacement": f.displacement,
            "holds": wanted.held_by(f),
        })
    };
    let rounds: Vec<Value> = found
        .rounds
        .iter()
        .enumerate()
        .map(|(index, round)| {
            let mut out = match &round.found {
                Ok(f) => of(f),
                Err(why) => json!({"error": why, "holds": false}),
            };
            out["round"] = json!(index + 1);
            // A print of one infill density, before any iteration.
            out["even"] = json!(print && round.iterations == 0);
            out["iterations"] = json!(round.iterations);
            out["settled"] = json!(round.settled);
            out["share"] = json!(round.share);
            out["chosen"] = json!(found.chosen == Some(index));
            out
        })
        .collect();
    let buckling: Vec<Value> = found
        .buckling
        .iter()
        .map(|case| {
            json!({
                "load_case": case.load_case,
                "multiplier": case.multiplier,
                // None up to there in the loads' own direction.
                "no_multiplier_up_to": (case.multiplier.is_none() && case.why.is_none())
                    .then_some(mitcad_fea::modal::BUCKLING_SEARCH),
                "at": case.place,
                "below_wanted": case.multiplier.is_some_and(|m| m < wanted.safety_factor),
                "error": case.why,
            })
        })
        .collect();
    let mut out = found.found().map_or_else(|| json!({"holds": false}), of);
    out["wanted"] = json!({
        "safety_factor": wanted.safety_factor,
        "max_displacement": wanted.max_displacement,
    });
    out["end"] = json!(match found.end {
        LightestEnd::Found => "found",
        LightestEnd::Rounds => "rounds",
        LightestEnd::Least => "least",
        LightestEnd::NotHeld => "not_held",
        LightestEnd::Stopped => "stopped",
    });
    out["rounds"] = json!(rounds);
    out["buckling"] = json!(buckling);
    out["messages"] = json!(messages(found, print));
    out
}

/// What is to be said of the result, the first of whether it holds.
fn messages(found: &Lightest, print: bool) -> Vec<Value> {
    let holds = found.holds();
    let level = if !holds {
        "warning"
    } else if matches!(found.end, LightestEnd::Stopped | LightestEnd::Rounds) {
        "information"
    } else {
        "success"
    };
    let mut out = vec![json!({"id": "end", "level": level, "text": found.message(print)})];
    let settled = found
        .chosen
        .and_then(|index| found.rounds.get(index))
        .is_none_or(|round| round.settled);
    if !settled && found.end != LightestEnd::Stopped {
        out.push(json!({"id": "not_settled", "level": "information", "text": NOT_SETTLED}));
    }
    for case in &found.buckling {
        if let Some(text) = case.message(found.wanted.safety_factor) {
            out.push(json!({
                "id": "buckling",
                "level": if case.multiplier.is_some() { "warning" } else { "information" },
                "text": text,
                "load_case": case.load_case,
                "at": case.place,
            }));
        }
    }
    if print {
        out.push(json!({"id": "estimate", "level": "information", "text": PRINT_ESTIMATE}));
    }
    out
}

/// The round each design iteration was of, from the rounds' counts; the ones
/// after them (a round that was stopped) are of the next.
pub(super) fn round_of(found: &Lightest, iteration: usize) -> usize {
    let mut end = 0;
    for (index, round) in found.rounds.iter().enumerate() {
        end += round.iterations;
        if iteration < end {
            return index + 1;
        }
    }
    found.rounds.len() + 1
}

/// Where a running search for the lightest shape is: the round of the most
/// there are, what it does (`optimise`, `check` or `buckling`), the mass so
/// far (kg) and the lowest safety factor, by the voxels while it optimises
/// and by the body once that is analysed.
pub(super) fn shape_progress(
    live: &TopologyLive,
    density: Option<f64>,
    strength: Option<f64>,
) -> Option<Value> {
    let at = live.lightest?;
    let volume: f64 = live.density.iter().sum::<f64>() * live.grid.size.powi(3);
    let by_voxels = live
        .history
        .last()
        .map(|step| step.stress)
        .filter(|stress| *stress > 0.0)
        .and_then(|stress| strength.map(|s| s / stress));
    let by_body = at.found.map(|found| found.lowest());
    let (step, factor) = match at.step {
        LightestStep::Optimising => ("optimise", by_voxels),
        LightestStep::Checking => ("check", by_voxels),
        LightestStep::Buckling => ("buckling", by_body.or(by_voxels)),
    };
    Some(json!({
        "round": at.round,
        "rounds": MAX_ROUNDS,
        "step": step,
        // mm³ · g/cm³ = 1e-6 kg.
        "mass": density.map(|d| volume * d * 1e-6),
        "safety_factor": factor,
        "checked_safety_factor": by_body,
    }))
}

fn text_of(value: &Value) -> String {
    value.as_f64().map_or_else(|| "none".to_owned(), number)
}

fn with_unit(value: &Value, unit: Unit) -> String {
    value
        .as_f64()
        .map_or_else(|| "none".to_owned(), |v| unit.text(v))
}

/// A share of 0 to 1 in percent, to a tenth.
fn share_text(share: f64) -> String {
    format!("{}\u{a0}%", number((1000.0 * share).round() / 10.0))
}

/// The report's part on the lightest shape or print `found`
/// ([`lightest_json`]) with what is common to the two: the mass, the share
/// `share` of the design space or the mean infill, the lowest safety factor
/// and the displacement beside what is wanted, the buckling, the rounds and
/// what is said of it.
pub(super) fn lightest_html(
    out: &mut String,
    found: &Value,
    print: bool,
    share: Option<f64>,
    units: &Units,
) {
    let mass = if print { units.print_mass } else { units.mass };
    let share_name = if print {
        "Mean infill"
    } else {
        "Share of the design space"
    };
    let wanted = &found["wanted"];
    let none = String::new;
    let mut rows = vec![
        vec!["Mass".to_owned(), with_unit(&found["mass"], mass), none()],
        vec![
            share_name.to_owned(),
            share.map_or_else(|| "none".to_owned(), share_text),
            none(),
        ],
        vec![
            "Lowest safety factor".to_owned(),
            text_of(&found["safety_factor"]),
            format!("at least {}", text_of(&wanted["safety_factor"])),
        ],
    ];
    if found["kept_safety_factor"].is_number() {
        rows.push(vec![
            "Lowest safety factor in the kept regions".to_owned(),
            text_of(&found["kept_safety_factor"]),
            none(),
        ]);
    }
    rows.push(vec![
        "Largest displacement of the loaded faces".to_owned(),
        with_unit(&found["displacement"], units.length),
        if wanted["max_displacement"].is_number() {
            format!(
                "at most {}",
                with_unit(&wanted["max_displacement"], units.length)
            )
        } else {
            "not limited".to_owned()
        },
    ]);
    for case in found["buckling"].as_array().into_iter().flatten() {
        let value = match (&case["multiplier"], &case["no_multiplier_up_to"]) {
            (Value::Null, Value::Null) => "not worked out".to_owned(),
            (Value::Null, limit) => format!("none up to {}", text_of(limit)),
            (multiplier, _) => text_of(multiplier),
        };
        rows.push(vec![
            format!(
                "Buckling multiplier, {}",
                escape(case["load_case"].as_str().unwrap_or_default())
            ),
            value,
            format!("at least {}", text_of(&wanted["safety_factor"])),
        ]);
    }
    table(out, &["Value", "Result", "Wanted"], &rows);
    let rounds: Vec<Vec<String>> = found["rounds"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|round| {
            let number = text_of(&round["round"]);
            vec![
                if round["chosen"] == true {
                    format!("{number} (chosen)")
                } else {
                    number
                },
                if round["even"] == true {
                    "one infill density".to_owned()
                } else {
                    text_of(&round["iterations"])
                },
                share_text(round["share"].as_f64().unwrap_or(0.0)),
                with_unit(&round["mass"], mass),
                match round["error"].as_str() {
                    Some(why) => escape(why),
                    None => text_of(&round["safety_factor"]),
                },
                if round["holds"] == true { "yes" } else { "no" }.to_owned(),
            ]
        })
        .collect();
    table(
        out,
        &[
            "Round",
            "Iterations",
            share_name,
            "Mass",
            "Lowest safety factor",
            "Holds",
        ],
        &rounds,
    );
    for message in found["messages"].as_array().into_iter().flatten() {
        let mut rest = message["text"].as_str().unwrap_or_default().chars();
        let first: String = rest
            .next()
            .into_iter()
            .flat_map(char::to_uppercase)
            .collect();
        let _ = writeln!(
            out,
            "<p class=\"{}\">{first}{}.</p>",
            if message["level"] == "warning" {
                "warning"
            } else {
                "note"
            },
            escape(rest.as_str())
        );
    }
}

/// The report's part on the lightest print, an optimised infill `found`: its
/// walls and zones beside the lightest uniform infill that holds and the
/// study's own print, then what [`lightest_html`] writes and every wall loop
/// count tried.
pub(super) fn lightest_print_html(out: &mut String, found: &Value, units: &Units) {
    let lightest = &found["lightest"];
    out.push_str("<h3>Lightest print</h3>\n");
    let percent = |value: &Value| {
        value
            .as_f64()
            .map_or_else(|| "none".to_owned(), |v| format!("{}\u{a0}%", number(v)))
    };
    let zones: Vec<String> = found["zones"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|zone| {
            format!(
                "{} in {} of the infill",
                percent(&zone["density"]),
                share_text(zone["share"].as_f64().unwrap_or(0.0))
            )
        })
        .collect();
    let (uniform, own) = (&found["uniform"], &lightest["own"]);
    let estimate = &found["estimate"];
    let filament = |side: &str| {
        estimate[side]["filament_length"]
            .as_f64()
            .map_or_else(|| "none".to_owned(), |m| format!("{}\u{a0}m", number(m)))
    };
    let grams = |value: &Value| with_unit(value, units.print_mass);
    let row = |name: &str, own_value: String, uniform: String, print: String| {
        vec![name.to_owned(), own_value, uniform, print]
    };
    let rows = vec![
        row(
            "Wall loops",
            text_of(&found["wall_loops"]),
            text_of(&uniform["wall_loops"]),
            text_of(&own["wall_loops"]),
        ),
        row(
            "Infill",
            zones.join("<br>"),
            percent(&uniform["density"]),
            percent(&own["density"]),
        ),
        row(
            "Mass",
            grams(&found["mass"]),
            grams(&uniform["mass"]),
            grams(&own["mass"]),
        ),
        row(
            "Lowest material safety factor",
            text_of(&lightest["material_safety"]),
            text_of(&uniform["min_material_safety"]),
            text_of(&own["min_material_safety"]),
        ),
        row(
            "Lowest layer adhesion safety factor",
            text_of(&lightest["layer_safety"]),
            text_of(&uniform["min_layer_safety"]),
            text_of(&own["min_layer_safety"]),
        ),
        row(
            "Estimated filament",
            filament("zones"),
            filament("uniform"),
            filament("own"),
        ),
    ];
    table(
        out,
        &[
            "Value",
            "Lightest print",
            "Lightest uniform infill that holds",
            "The study's own print",
        ],
        &rows,
    );
    lightest_html(
        out,
        lightest,
        true,
        found["mean_density"].as_f64().map(|v| v / 100.0),
        units,
    );
    let tried: Vec<Vec<String>> = found["tried"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|t| {
            let loops = text_of(&t["wall_loops"]);
            vec![
                if t["chosen"] == true {
                    format!("{loops} (chosen)")
                } else {
                    loops
                },
                grams(&t["mass"]),
                match t["outcome"].as_str() {
                    Some("no_interior") => "no interior left",
                    Some("too_weak") => "does not hold at the highest infill",
                    Some("not_lighter") => "no lighter even at the lowest infill",
                    _ => "holds",
                }
                .to_owned(),
                text_of(&t["min_material_safety"]),
                text_of(&t["min_layer_safety"]),
            ]
        })
        .collect();
    table(
        out,
        &[
            "Wall loops tried",
            "Mass",
            "Outcome",
            "Material safety factor",
            "Layer adhesion safety factor",
        ],
        &tried,
    );
    out.push_str("<p class=\"note\">The least infill with which both safety factors hold is looked for with each wall loop count, rounded up into levels and zones and analyzed as printed. The search finds a light print, not the lightest there is.</p>\n");
}

#[cfg(test)]
mod tests {
    use super::*;
    use mitcad_fea::topology::lightest::{Buckling, Round, Wanted};

    fn found(factor: f64) -> Found {
        Found {
            amount: 1000.0,
            factor,
            layer_factor: None,
            kept_factor: Some(1.5),
            displacement: 0.2,
        }
    }

    fn search() -> Lightest {
        let round = |iterations: usize, factor: f64| Round {
            iterations,
            settled: true,
            share: 0.3,
            found: Ok(found(factor)),
        };
        Lightest {
            wanted: Wanted {
                safety_factor: 2.0,
                max_displacement: Some(0.5),
            },
            rounds: vec![round(40, 1.8), round(20, 2.05)],
            chosen: Some(1),
            end: LightestEnd::Found,
            buckling: vec![Buckling {
                load_case: "Push".to_owned(),
                multiplier: Some(1.2),
                place: Some([1.0, 2.0, 3.0]),
                why: None,
            }],
        }
    }

    #[test]
    fn a_shape_is_told_with_its_rounds_and_its_buckling() {
        let json = lightest_json(&search(), false, &|volume| Some(volume * 7.85e-6));
        assert_eq!(json["holds"], true);
        assert_eq!(json["end"], "found");
        assert_eq!(json["safety_factor"], 2.05);
        assert_eq!(json["kept_safety_factor"], 1.5);
        assert_eq!(json["wanted"]["max_displacement"], 0.5);
        assert!((json["mass"].as_f64().unwrap() - 0.00785).abs() < 1e-12);
        assert_eq!(json["rounds"][0]["holds"], false);
        assert_eq!(json["rounds"][1]["chosen"], true);
        assert_eq!(json["buckling"][0]["below_wanted"], true);
        let messages = json["messages"].as_array().unwrap();
        assert_eq!(messages.len(), 2);
        assert_eq!(messages[0]["level"], "success");
        assert_eq!(messages[1]["id"], "buckling");
        assert_eq!(messages[1]["at"], json!([1.0, 2.0, 3.0]));
        assert_eq!(round_of(&search(), 39), 1);
        assert_eq!(round_of(&search(), 40), 2);
        assert_eq!(round_of(&search(), 60), 3);
    }

    #[test]
    fn the_report_gives_it_in_the_studys_units() {
        use crate::simulation_report::ReportUnits;
        let json = lightest_json(&search(), false, &|_| Some(0.907_184_74));
        let html = |units| {
            let mut out = String::new();
            lightest_html(&mut out, &json, false, Some(0.3), &Units::of(units));
            out
        };
        let metric = html(ReportUnits::Metric);
        assert!(metric.contains("<td>0.9072 kg</td>"), "{metric}");
        assert!(metric.contains("<td>at most 0.5 mm</td>"), "{metric}");
        assert!(metric.contains("Buckling multiplier, Push"), "{metric}");
        assert!(metric.contains("2 (chosen)"), "{metric}");
        assert!(
            metric.contains("<p class=\"warning\">A thin member can buckle in Push"),
            "{metric}"
        );
        let inch = html(ReportUnits::Inch);
        assert!(inch.contains("<td>2 lb</td>"), "{inch}");
        assert!(inch.contains("<td>at most 0.01969 in</td>"), "{inch}");
    }

    #[test]
    fn a_print_says_that_its_strength_is_an_estimate() {
        let mut print = search();
        print.buckling.clear();
        print.rounds[0].iterations = 0;
        print.rounds[1].settled = false;
        for round in &mut print.rounds {
            if let Ok(found) = &mut round.found {
                found.layer_factor = Some(2.02);
            }
        }
        let json = lightest_json(&print, true, &Some::<f64>);
        assert_eq!(json["material_safety"], 2.05);
        assert_eq!(json["layer_safety"], 2.02);
        assert_eq!(json["safety_factor"], 2.02);
        assert_eq!(json["rounds"][0]["even"], true);
        let ids: Vec<&str> = json["messages"]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| m["id"].as_str().unwrap())
            .collect();
        assert_eq!(ids, ["end", "not_settled", "estimate"]);
    }
}
