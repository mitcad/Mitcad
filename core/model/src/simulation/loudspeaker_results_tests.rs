// SPDX-License-Identifier: MIT
//! Tests of what a loudspeaker study makes of its solves (mitcad#7998): the
//! filters over a solved inside, a fit written back into the study's rows,
//! and the files of Save Response.

use super::super::loudspeaker_box::{AirSide, FoundPort};
use super::super::loudspeaker_inside::{InsideWay, phasors};
use super::super::loudspeaker_response::tests::{closed, lossless, woofer};
use super::*;
use crate::driver_data::MeasuredCurve;
use crate::simulation::crossover::{
    FilterFamily, FilterKind, SoldValues, StudyFilter, StudyFit, StudyWay,
};
use crate::simulation::loudspeaker_response::box_setup;

fn low_pass(frequency: f64) -> StudyFilter {
    StudyFilter::new(FilterKind::LowPass {
        family: FilterFamily::Butterworth,
        order: 2,
        frequency,
        load: None,
    })
}

fn way(name: &str, driver: &StudyDriver, filters: Vec<StudyFilter>) -> StudyWay {
    StudyWay {
        name: name.to_owned(),
        drivers: vec![driver.occurrence.clone()],
        series: false,
        filters,
        amplifier: 1,
        wire: 1.0,
    }
}

/// An inside that answers as the circuit does sounds as Box Response through
/// the same filters, also where a driver's measured curve counts: it takes
/// the driver's part once, not beside the solved one.
#[test]
fn an_inside_like_the_circuit_sounds_like_box_response() {
    let mut drivers = [woofer(1), woofer(2)];
    drivers[1].given.response = Some(MeasuredCurve {
        points: vec![[200.0, 84.0, 0.0], [900.0, 90.0, 0.0]],
        used_above: Some(300.0),
        file: None,
    });
    let mut values = lossless();
    values.ways = vec![
        way("Low", &drivers[0], vec![low_pass(250.0)]),
        way(
            "High",
            &drivers[1],
            vec![StudyFilter::new(FilterKind::Gain { gain: -3.0 })],
        ),
    ];
    let setup = box_setup(&values, &drivers, &closed(40.0, 2)).unwrap();
    let frequencies = vec![40.0, 100.0, 250.0, 320.0, 500.0, 800.0];
    let solved = setup.model.respond(&frequencies).unwrap();
    let inside = InsideResults {
        frequencies: frequencies.clone(),
        ways: solved
            .channels
            .iter()
            .map(|channel| InsideWay {
                impedance: phasors(&channel.impedance),
                pressure: phasors(&channel.pressure),
                cones: channel
                    .driver_flow
                    .iter()
                    .enumerate()
                    .map(|(d, flow)| {
                        let area = setup.model.drivers[d].driver.sd;
                        phasors(&flow.iter().map(|q| q / area).collect::<Vec<_>>())
                    })
                    .collect(),
                ..InsideWay::default()
            })
            .collect(),
        ..InsideResults::default()
    };
    let sound = inside_sound(&values, &setup, &drivers, &inside).unwrap();
    for (at, f) in frequencies.iter().enumerate() {
        let (own, wanted) = (sound.level[at], sound.box_level[at]);
        assert!((own - wanted).abs() < 1e-6, "{f} Hz: {own}, {wanted}");
    }
    assert_eq!(sound.ways.len(), 2);
    assert!(sound.panels.is_empty() && sound.liveliest.is_none());
}

/// A port that opens to twice its section at the mouth pushes the same air
/// out: the solved speed is the mouth's, not the narrow part's.
#[test]
fn a_flared_port_pushes_its_mouths_air() {
    let drivers = [woofer(1)];
    let values = lossless();
    let mut air = closed(30.0, 1);
    air.ports = vec![FoundPort {
        from: AirSide::Chamber(0),
        to: AirSide::Outside,
        length: 120.0,
        area: 2_000.0,
        mouth_area: 4_000.0,
        even_length: 110.0,
        mouth: [0.0; 3],
        out: [0.0, 0.0, 1.0],
        wall_behind: None,
    }];
    let setup = box_setup(&values, &drivers, &air).unwrap();
    let frequencies = vec![40.0, 80.0];
    let circuit = setup.model.respond(&frequencies).unwrap();
    let channel = &circuit.channels[0];
    let over =
        |flow: &[Complex], area: f64| phasors(&flow.iter().map(|q| q / area).collect::<Vec<_>>());
    let inside = InsideResults {
        frequencies: frequencies.clone(),
        ways: vec![InsideWay {
            impedance: phasors(&channel.impedance),
            pressure: phasors(&channel.pressure),
            cones: vec![over(
                &channel.driver_flow[0],
                setup.model.drivers[0].driver.sd,
            )],
            mouths: vec![over(&channel.port_flow[0], 4e-3)],
            ..InsideWay::default()
        }],
        ..InsideResults::default()
    };
    let ways = way_motions(&setup, &drivers, Some(&inside), &frequencies).unwrap();
    for (found, wanted) in ways[0].0.ports[0].iter().zip(&channel.port_flow[0]) {
        assert!(
            (found - wanted).norm() < 1e-9 * wanted.norm(),
            "{found} {wanted}"
        );
    }
}

/// The fitted parts come back into the study's own rows as values that are
/// sold, and the study then plays as the fit says it does.
#[test]
fn a_fit_puts_parts_that_are_sold_into_the_rows() {
    let drivers = [woofer(1)];
    let mut values = lossless();
    values.ways = vec![way("Low", &drivers[0], vec![low_pass(1500.0)])];
    values.fit = StudyFit {
        from: 100.0,
        to: 3000.0,
        slope: -3.0,
        capacitors: SoldValues::E12,
        coils: SoldValues::E12,
        ..StudyFit::default()
    };
    let air = closed(20.0, 1);
    let setup = box_setup(&values, &drivers, &air).unwrap();
    let solves = Solves::default();
    let (fitted, outcome) =
        fitted_crossover(&values, &setup, &drivers, &solves, Basis::Box).unwrap();
    assert!(outcome.fitted < outcome.before, "{outcome:?}");
    assert!(outcome.sold >= outcome.fitted - 1e-9, "{outcome:?}");

    let parts = crossover_parts(&fitted, &setup).unwrap();
    assert_eq!(parts.len(), 2);
    for part in &parts {
        let decade = part.value.log10().floor();
        let digits = part.value / 10f64.powf(decade);
        let sold = mitcad_acoustics::crossover::Series::E12
            .values()
            .iter()
            .any(|v| (digits / v - 1.0).abs() < 1e-6 || (digits / v - 10.0).abs() < 1e-5);
        assert!(sold, "{part:?}");
    }

    // The same difference from the target, from the study itself.
    let frequencies = mitcad_acoustics::frequencies(100.0, 3000.0, 24);
    let setup = box_setup(&fitted, &drivers, &air).unwrap();
    let played = answer(&fitted, &drivers, &setup, &frequencies).unwrap();
    let middle = (100.0f64 * 3000.0).sqrt();
    let square = frequencies
        .iter()
        .zip(&played.sum.pressure[0])
        .map(|(f, p)| {
            let wanted = outcome.level - 3.0 * (f / middle).log2();
            (mitcad_acoustics::level(*p) - wanted).powi(2)
        })
        .sum::<f64>();
    let off = (square / frequencies.len() as f64).sqrt();
    assert!((off - outcome.sold).abs() < 0.05, "{off}, {outcome:?}");
}

/// A fit over the radiation is refused while that is not solved, and one
/// without a value to change.
#[test]
fn a_fit_that_cannot_be_is_refused_in_words() {
    let drivers = [woofer(1)];
    let mut values = lossless();
    values.ways = vec![way("Low", &drivers[0], vec![low_pass(1500.0)])];
    let setup = box_setup(&values, &drivers, &closed(20.0, 1)).unwrap();
    let solves = Solves::default();
    let error = fitted_crossover(&values, &setup, &drivers, &solves, Basis::Radiation).unwrap_err();
    assert!(error.contains("is not solved"), "{error}");
    values.ways[0].filters[0].held = true;
    let error = fitted_crossover(&values, &setup, &drivers, &solves, Basis::Box).unwrap_err();
    assert!(error.contains("no filter value to fit"), "{error}");
}

/// Two ways on one amplifier: the whole, each way and the impedance have a
/// file that is read back, and the active filters are listed in words.
#[test]
fn the_saved_files_are_read_back() {
    let drivers = [woofer(1), woofer(2)];
    let mut values = lossless();
    values.ways = vec![
        way("Low / bass", &drivers[0], vec![low_pass(300.0)]),
        way(
            "High",
            &drivers[1],
            vec![
                StudyFilter::new(FilterKind::ActiveHighPass {
                    family: FilterFamily::LinkwitzRiley,
                    order: 4,
                    frequency: 300.0,
                }),
                StudyFilter::new(FilterKind::Delay { delay: 0.25 }),
            ],
        ),
    ];
    let air = closed(40.0, 2);
    let setup = box_setup(&values, &drivers, &air).unwrap();
    let response =
        crate::simulation::loudspeaker_response::box_response(&values, &drivers, &air).unwrap();
    let curves = SavedCurves {
        frequencies: &response.frequencies,
        level: &response.level,
        phase: &response.phase,
        ways: &response.ways,
        impedance: &response.impedance,
        aside: Vec::new(),
    };
    let files = saved_files(&values, &setup, &curves, "Box, Loudspeaker1").unwrap();
    let suffixes: Vec<&str> = files.iter().map(|f| f.suffix.as_str()).collect();
    assert_eq!(
        suffixes,
        [".frd", "-Low-bass.frd", "-High.frd", ".zma", "-filters.txt"]
    );
    // An angle's files come after the listener's.
    let aside = SavedCurves {
        aside: vec![AsideCurves {
            name: "right-30".to_owned(),
            level: response.level.clone(),
            phase: response.phase.clone(),
            ways: response.ways.clone(),
        }],
        ..curves
    };
    let beside = saved_files(&values, &setup, &aside, "Box, Loudspeaker1").unwrap();
    assert_eq!(beside.len(), files.len() + 3);
    assert_eq!(beside[3].suffix, "-right-30.frd");
    assert_eq!(beside[4].suffix, "-Low-bass-right-30.frd");
    // Groups whose names differ in punctuation or capitals alone, or are an
    // angle's, get files of their own.
    let mut alike = values.clone();
    let suffixes = |values: &StudyLoudspeaker, names: [&str; 2]| -> Vec<String> {
        let named = |ways: &[WayCurve]| -> Vec<WayCurve> {
            ways.iter()
                .zip(names)
                .map(|(way, name)| WayCurve {
                    name: name.to_owned(),
                    ..way.clone()
                })
                .collect()
        };
        let ways = named(&response.ways);
        let curves = SavedCurves {
            frequencies: &response.frequencies,
            level: &response.level,
            phase: &response.phase,
            ways: &ways,
            impedance: &response.impedance,
            aside: vec![AsideCurves {
                name: "right-30".to_owned(),
                level: response.level.clone(),
                phase: response.phase.clone(),
                ways: ways.clone(),
            }],
        };
        let files = saved_files(values, &setup, &curves, "Box").unwrap();
        files.into_iter().map(|f| f.suffix).collect()
    };
    alike.ways[0].name = "Low 1".to_owned();
    alike.ways[1].name = "low/1".to_owned();
    assert_eq!(
        suffixes(&alike, ["Low 1", "low/1"])[..6],
        [
            ".frd",
            "-Low-1.frd",
            "-low-1-2.frd",
            "-right-30.frd",
            "-Low-1-right-30.frd",
            "-low-1-right-30-2.frd"
        ]
    );
    alike.ways[0].name = "Right 30".to_owned();
    assert_eq!(
        suffixes(&alike, ["Right 30", "High"])[1..4],
        ["-Right-30.frd", "-High.frd", "-right-30-2.frd"]
    );
    let whole = mitcad_acoustics::files::read_frd(&files[0].text).unwrap();
    assert_eq!(whole.values.len(), response.level.len());
    for (read, own) in whole.values.iter().zip(&response.level) {
        assert!((read - own).abs() < 0.01, "{read} {own}");
    }
    let impedance = mitcad_acoustics::files::read_zma(&files[3].text).unwrap();
    assert!((impedance.values[50] / response.impedance[0].size[50] - 1.0).abs() < 1e-3);
    let text = &files[4].text;
    assert!(
        text.contains("High-pass 300.0 Hz, Linkwitz-Riley, order 4")
            && text.contains("Delay 0.250 ms")
            && !text.contains("bass"),
        "{text}"
    );
}
