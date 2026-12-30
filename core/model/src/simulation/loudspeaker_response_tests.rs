// SPDX-License-Identifier: MIT
//! Box Response of a study (mitcad#7998): that the design's millimeters and
//! the data sheet's units reach the calculation, against the closed formulas
//! of a driver on a closed box, and what the study makes of a measured curve,
//! of drivers joined two ways and of a tuning. The calculation itself is
//! tested in `mitcad-acoustics`.

use super::*;
use crate::ids::OccurrenceUid;
use crate::simulation::crossover::StudyWay;
use crate::simulation::loudspeaker::BoxLosses;
use crate::simulation::loudspeaker_box::{AirChamber, AirSide, DriverSides, FoundPort};

/// A woofer of 140 cm² without a coil inductance.
pub(in crate::simulation) fn woofer(place: u32) -> StudyDriver {
    let values = [
        ("re", 6.0),
        ("bl", 7.0),
        ("mms", 20.0),
        ("cms", 1.0),
        ("rms", 1.0),
        ("sd", 140.0),
        ("le", 0.0),
    ];
    StudyDriver {
        component: ComponentUid(place),
        occurrence: OccurrencePath(vec![OccurrenceUid(place)]),
        name: format!("Woofer {place}"),
        given: DriverGiven {
            values: values.into_iter().collect(),
            ..DriverGiven::default()
        },
        placement: Transform::IDENTITY,
    }
}

/// Chambers of these volumes in litres.
fn chambers(litres: &[f64]) -> Vec<AirChamber> {
    litres
        .iter()
        .map(|volume| AirChamber {
            volume: volume * 1e6,
            damping: Vec::new(),
            point: [0.0; 3],
            surface: Default::default(),
        })
        .collect()
}

/// `count` drivers that look out of one closed box.
pub(in crate::simulation) fn closed(litres: f64, count: usize) -> BoxAir {
    BoxAir {
        chambers: chambers(&[litres]),
        drivers: vec![
            DriverSides {
                front: AirSide::Outside,
                rear: AirSide::Chamber(0),
            };
            count
        ],
        ..BoxAir::default()
    }
}

fn port(from: usize, length: f64) -> FoundPort {
    FoundPort {
        from: AirSide::Chamber(from),
        to: AirSide::Outside,
        length,
        area: 2_000.0,
        mouth_area: 2_000.0,
        even_length: length,
        mouth: [0.0; 3],
        out: [0.0, 0.0, 1.0],
        wall_behind: None,
    }
}

/// Without losses, so that the formulas hold exactly.
pub(in crate::simulation) fn lossless() -> StudyLoudspeaker {
    StudyLoudspeaker {
        losses: BoxLosses {
            absorption: 0.0,
            leak: 0.0,
            port: 0.0,
        },
        ..StudyLoudspeaker::default()
    }
}

/// A closed box of 20 litres (R. H. Small, "Closed-box loudspeaker systems",
/// J. Audio Eng. Soc. 20 (1972)): the resonance and Q of the driver grow by
/// √(1 + Vas/Vb), and the level is that of a second order high-pass over the
/// pressure Bl·Sd·ρ·U / (2π·Re·Mms) at 1 m in front of a large wall.
#[test]
fn a_closed_box_answers_as_the_formulas_say() {
    let values = lossless();
    let woofers = [woofer(1)];
    let air = values.air();
    let driver = woofers[0].given.driver(&air).unwrap();
    let response = box_response(&values, &woofers, &closed(20.0, 1)).unwrap();
    assert_eq!(response.box_type, BoxType::Closed);
    let grows = (1.0 + driver.vas(&air) / 0.020).sqrt();
    let (resonance, quality) = (driver.fs() * grows, driver.qts(0.0) * grows);
    let row = &response.chambers[0];
    assert!((row.volume - 20.0).abs() < 1e-9);
    assert!((row.resonance.unwrap() / resonance - 1.0).abs() < 5e-3);
    // The filters see the driver as it is in the box; with a port, in free
    // air.
    let load = |air: &BoxAir| box_setup(&values, &woofers, air).unwrap().ways[0].load;
    let seen = load(&closed(20.0, 1));
    assert!((seen.resonance / resonance - 1.0).abs() < 5e-3);
    let whole = seen.qms * seen.qes / (seen.qms + seen.qes);
    assert!((whole / quality - 1.0).abs() < 5e-3);
    let mut vented = closed(20.0, 1);
    vented.ports = vec![port(0, 120.0)];
    assert!((load(&vented).resonance / driver.fs() - 1.0).abs() < 1e-9);
    let plateau = air.density * 7.0 * 0.0140 * 2.83 / (TAU * 6.0 * 0.020);
    for (f, level) in response.frequencies.iter().zip(&response.level) {
        let x = f / resonance;
        let high_pass = x * x / ((1.0 - x * x).powi(2) + (x / quality).powi(2)).sqrt();
        let wanted = 20.0 * (plateau * high_pass / 20e-6).log10();
        assert!((level - wanted).abs() < 0.1, "{f} Hz: {level}, {wanted}");
    }
}

/// A tweeter closed at its back in a woofer's box: each driver's impedance
/// is what it has without the other, and the box stays a closed one.
#[test]
fn a_driver_closed_at_its_back_does_not_meet_the_box() {
    let mut values = lossless();
    let mut air = closed(20.0, 2);
    air.drivers[1].rear = AirSide::Closed;
    let drivers = [woofer(1), woofer(2)];
    let way = |place: usize| StudyWay {
        name: format!("Way {place}"),
        drivers: vec![drivers[place].occurrence.clone()],
        series: false,
        filters: Vec::new(),
        amplifier: place as u32 + 1,
        wire: 1.0,
    };
    values.ways = vec![way(0), way(1)];
    let both = box_response(&values, &drivers, &air).unwrap();
    assert_eq!(both.box_type, BoxType::Closed);
    let alone = box_response(&lossless(), &drivers[..1], &closed(20.0, 1)).unwrap();
    assert_eq!(both.chambers[0].resonance, alone.chambers[0].resonance);
    for (own, wanted) in both.impedance[0].size.iter().zip(&alone.impedance[0].size) {
        assert!((own / wanted - 1.0).abs() < 1e-9);
    }
    // The closed one swings at its own resonance: its impedance peaks there.
    let own = &both.impedance[1].size;
    let peak = (0..own.len())
        .max_by(|a, b| own[*a].total_cmp(&own[*b]))
        .unwrap();
    let resonance = drivers[1].given.driver(&values.air()).unwrap().fs();
    assert!((both.frequencies[peak] / resonance - 1.0).abs() < 0.04);
}

/// The type of a box by what is found, and its tuning by the name of what
/// makes it: a port into the inner chamber, a passive radiator, a driver
/// between two chambers.
#[test]
fn a_box_is_told_by_what_was_found_in_it() {
    let mut values = lossless();
    let mut vented = closed(30.0, 1);
    vented.ports = vec![port(0, 120.0)];
    let rim = crate::simulation::loudspeaker::Rim {
        body: crate::simulation::StudyBody {
            body: "F1.b0".parse().expect("a body"),
            occurrence: OccurrencePath::default(),
        },
        edges: Vec::new(),
    };
    values.ports = vec![crate::simulation::loudspeaker::StudyPort {
        name: "Port 1".to_owned(),
        mouth: rim,
        inner: None,
        length: None,
        parameter: None,
    }];
    let response = box_response(&values, &[woofer(1)], &vented).unwrap();
    assert_eq!(response.box_type, BoxType::Vented);
    assert_eq!(response.tunings.len(), 1);
    assert_eq!(response.tunings[0].by, "Port 1");

    // The length that gives another tuning gives it; a length typed in the
    // study counts instead of the one found.
    let change = port_change_for(&values, &[woofer(1)], &vented, 0, 35.0).unwrap();
    values.ports[0].length = Some(120.0 + change);
    let response = box_response(&values, &[woofer(1)], &vented).unwrap();
    assert!((response.tunings[0].frequency / 35.0 - 1.0).abs() < 1e-6);

    let band_pass = BoxAir {
        chambers: chambers(&[20.0, 10.0]),
        drivers: vec![DriverSides {
            front: AirSide::Chamber(1),
            rear: AirSide::Chamber(0),
        }],
        ports: vec![port(1, 60.0)],
        ..BoxAir::default()
    };
    values.ports[0].length = None;
    let response = box_response(&values, &[woofer(1)], &band_pass).unwrap();
    assert_eq!(response.box_type, BoxType::BandPass);
    // Only the closed chamber has a resonance of its driver.
    assert!(response.chambers[0].resonance.is_some());
    assert_eq!(response.chambers[1].resonance, None);

    values.ports.clear();
    let mut passive = woofer(2);
    passive.name = "Passive".to_owned();
    passive.given.kind = DriverKind::PassiveRadiator;
    for key in ["re", "bl", "le"] {
        passive.given.values.remove(key);
    }
    let response = box_response(&values, &[woofer(1), passive], &closed(30.0, 2)).unwrap();
    assert_eq!(response.box_type, BoxType::PassiveRadiator);
    assert_eq!(response.tunings[0].by, "Passive");
    assert!(response.drivers[1].passive);
}

/// Two drivers in one box: one after another they are four times the
/// impedance of side by side, at every frequency; one that is in no way of
/// the crossover is named.
#[test]
fn drivers_are_joined_as_their_way_says() {
    let mut values = lossless();
    let woofers = [woofer(1), woofer(2)];
    let air = closed(40.0, 2);
    let way = |drivers: &[&StudyDriver], series| StudyWay {
        name: "Low".to_owned(),
        drivers: drivers.iter().map(|d| d.occurrence.clone()).collect(),
        series,
        filters: Vec::new(),
        amplifier: 1,
        wire: 1.0,
    };
    let both = [&woofers[0], &woofers[1]];
    values.ways = vec![way(&both, false)];
    let beside = box_response(&values, &woofers, &air).unwrap();
    values.ways = vec![way(&both, true)];
    let after = box_response(&values, &woofers, &air).unwrap();
    for (one, other) in beside.impedance[0]
        .size
        .iter()
        .zip(&after.impedance[0].size)
    {
        assert!((other / one - 4.0).abs() < 1e-6, "{one} {other}");
    }
    values.ways = vec![way(&both[..1], false)];
    let error = box_response(&values, &woofers, &air).unwrap_err();
    assert_eq!(error, "Woofer 2 is in no driver group of the crossover");
}

/// From the frequency the user gives on, a driver's measured level takes the
/// calculated one's place as a data sheet has it, 2.83 V at 1 m in a large
/// wall: twice the volts are 6 dB more, twice the way 6 dB less. Below it the
/// calculated one stays. A measured phase has the way to the microphone in
/// it, here 2 ms: it is taken out, so that the whole goes on in time.
#[test]
fn a_measured_curve_takes_over_from_its_frequency() {
    let calculated = box_response(&lossless(), &[woofer(1)], &closed(20.0, 1)).unwrap();
    let mut measured = woofer(1);
    let far = |f: f64| -360.0 * f * 2e-3;
    let points = calculated.frequencies.iter().zip(&calculated.phase);
    measured.given.response = Some(MeasuredCurve {
        points: points
            .filter(|(f, _)| (100.0..=10_000.0).contains(*f))
            .map(|(f, phase)| [*f, 80.0, (phase + far(*f)).rem_euclid(360.0)])
            .collect(),
        used_above: Some(1000.0),
        file: None,
    });
    let response = |values: &StudyLoudspeaker| {
        box_response(values, &[measured.clone()], &closed(20.0, 1)).unwrap()
    };
    let near = |value: f64, wanted: f64, off: f64| {
        assert!((value - wanted).abs() < off, "{value} is not {wanted}");
    };
    let at = |f: f64| calculated.frequencies.iter().position(|x| *x >= f).unwrap();
    let own = response(&lossless());
    near(own.level[at(500.0)], calculated.level[at(500.0)], 1e-9);
    // A third of an octave on it alone counts.
    for f in [1300.0, 5000.0, 9000.0] {
        near(own.level[at(f)], 80.0, 1e-6);
        let turn = own.phase[at(f)] - calculated.phase[at(f)];
        near(turn - 360.0 * (turn / 360.0).round(), 0.0, 0.5);
    }
    assert!(
        own.notes
            .iter()
            .any(|note| note.contains("Woofer 1 ends at"))
    );
    let louder = response(&StudyLoudspeaker {
        voltage: 5.66,
        ..lossless()
    });
    near(louder.level[at(2000.0)], 80.0 + 20.0 * 2f64.log10(), 1e-6);
    let farther = response(&StudyLoudspeaker {
        distance: 2000.0,
        ..lossless()
    });
    near(farther.level[at(2000.0)], 80.0 - 20.0 * 2f64.log10(), 1e-6);
    // One that begins above the frequency it is to be used from is refused.
    if let Some(curve) = &mut measured.given.response {
        curve.used_above = Some(50.0);
    }
    let error = box_response(&lossless(), &[measured.clone()], &closed(20.0, 1)).unwrap_err();
    assert!(error.contains("no point at 50 Hz"), "{error}");
}
