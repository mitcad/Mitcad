// SPDX-License-Identifier: MIT
//! Box Response against the papers' formulas (B2 to B4): Small,
//! "Closed-Box Loudspeaker Systems" (1972), "Vented-Box Loudspeaker
//! Systems" (1973) and "Passive-Radiator Loudspeaker Systems" (1974). The
//! goal is 0.5 % of a frequency and 0.1 dB; the formulas are the same
//! circuit, so the cases ask for more.

use std::f64::consts::{PI, SQRT_2, TAU};

use mitcad_acoustics::{
    Air, AlignmentKind, BoxModel, Chamber, ChamberLosses, Channel, Complex, Driver, DriverValues,
    Limit, MountedDriver, MountedRadiator, Mover, PassiveRadiator, Port, PortEnd, Quantity, Side,
    Wiring, alignments, decibels, frequencies,
};

use crate::drivers::woofer;
use crate::meshes::near;

const J: Complex = Complex::new(0.0, 1.0);

fn mounted(driver: Driver, front: Side, rear: Side) -> MountedDriver {
    MountedDriver {
        driver,
        front,
        rear,
        reversed: false,
    }
}

fn chamber(volume: f64) -> Chamber {
    Chamber {
        volume,
        losses: ChamberLosses::NONE,
        filling: None,
    }
}

fn single(driver: Driver, volume: f64) -> BoxModel {
    let mut model = BoxModel::new(Air::default());
    model.chambers.push(chamber(volume));
    model
        .drivers
        .push(mounted(driver, Side::Outside, Side::Chamber(0)));
    model.channels.push(Channel {
        wiring: Wiring::Driver(0),
        source_resistance: 0.0,
    });
    model
}

fn port(length: f64) -> Port {
    Port {
        from: Side::Chamber(0),
        to: Side::Outside,
        area: 1.96e-3,
        length,
        ends: [PortEnd::Free, PortEnd::Flanged],
        count: 1,
        quality: None,
    }
}

/// The level in the band over the box's resonance, for 2.83 V.
fn reference(driver: &Driver) -> f64 {
    driver
        .values(&Air::default())
        .get(Quantity::Sensitivity)
        .expect("a sensitivity")
}

#[test]
fn a_closed_box_has_smalls_response() {
    let (driver, air, volume) = (woofer(), Air::default(), 0.012);
    let model = single(driver, volume);
    let range = frequencies(10.0, 1_000.0, 24);
    let response = model.respond(&range).expect("a response");
    // fc / fs = Qtc / Qts = √(1 + Vas / Vb).
    let ratio = (1.0 + driver.vas(&air) / volume).sqrt();
    let (fc, qtc) = (driver.fs() * ratio, driver.qts(0.0) * ratio);
    let levels = response.channels[0].levels(2.83);
    for (at, f) in range.iter().enumerate() {
        let s = J * (f / fc);
        let shape = s * s / (s * s + s / qtc + 1.0);
        let wanted = reference(&driver) + decibels(shape.norm());
        assert!((levels[at] - wanted).abs() < 1e-3, "{f} Hz: {}", levels[at]);
        // The group delay of the same, by its phase's slope.
        let phase = |f: f64| {
            let s = J * (f / fc);
            (s * s / (s * s + s / qtc + 1.0)).arg()
        };
        let delay = -(phase(f * 1.0001) - phase(f * 0.9999)) / (TAU * 0.0002 * f);
        let found = response.channels[0].group_delay[at];
        assert!((found - delay).abs() < 1e-6 + 1e-3 * delay.abs(), "{f} Hz");
        // The impedance: the coil and the motor against the cone's forces.
        let w = TAU * f;
        let spring = 1.0 / driver.cms + driver.sd * driver.sd * air.stiffness() / volume;
        let cone = J * (w * driver.mms) + driver.rms + spring / (J * w);
        let wanted = driver.bl * driver.bl / cone + driver.re;
        let found = response.channels[0].impedance[at];
        assert!((found - wanted).norm() < 1e-6 * wanted.norm(), "{f} Hz");
        // The cone's way for 1 V.
        let wanted = driver.bl / (wanted * cone * J * w);
        let found = response.channels[0].excursion[0][at];
        assert!((found - wanted).norm() < 1e-6 * wanted.norm(), "{f} Hz");
    }
}

#[test]
fn a_vented_box_has_smalls_response() {
    let (driver, air, volume, leak) = (woofer(), Air::default(), 0.018, 7.0);
    let mut model = single(driver, volume);
    model.chambers[0].losses.leak = Some(leak);
    model.ports.push(port(0.12));
    // fb = 1 / 2π √(Map Cab), with the ends of Levine and Schwinger (free)
    // and of a piston in a wall.
    let radius = (1.96e-3 / PI).sqrt();
    let length = 0.12 + (0.6133 + 8.0 / (3.0 * PI)) * radius;
    let fb = 343.0 / TAU * (1.96e-3 / (length * volume)).sqrt();
    let tunings = model.tunings();
    assert_eq!(tunings.len(), 1);
    assert_eq!(tunings[0].mover, Mover::Port(0));
    assert!(near(tunings[0].frequency, fb, 1e-9));

    let range = frequencies(10.0, 1_000.0, 24);
    let response = model.respond(&range).expect("a response");
    let levels = response.channels[0].levels(2.83);
    let (fs, qt) = (driver.fs(), driver.qts(0.0));
    let (h, alpha) = (fb / fs, driver.vas(&air) / volume);
    let root = h.sqrt();
    let a1 = 1.0 / (leak * root) + root / qt;
    let a2 = (alpha + 1.0) / h + h + 1.0 / (leak * qt);
    let a3 = 1.0 / (qt * root) + root / leak;
    for (at, f) in range.iter().enumerate() {
        let s = J * (f / (fs * fb).sqrt());
        let below = (((s + a3) * s + a2) * s + a1) * s + 1.0;
        let wanted = reference(&driver) + decibels((s.powi(4) / below).norm());
        assert!((levels[at] - wanted).abs() < 1e-3, "{f} Hz: {}", levels[at]);
    }
    // The cone stands almost still at the tuning, the port's air moves.
    let at_tuning = model.respond(&[fb, 2.0 * fb]).expect("a response");
    let excursion = at_tuning.channels[0].peak_excursion(0, 2.83);
    let speed = at_tuning.channels[0].peak_port_speed(0, 2.83);
    assert!(excursion[0] < 0.5 * excursion[1] && speed[0] > 2.0 * speed[1]);
}

#[test]
fn a_port_is_cut_for_a_frequency() {
    let mut model = single(woofer(), 0.018);
    model.ports.push(port(0.12));
    model.ports.push(Port {
        area: 0.8e-3,
        length: 0.05,
        ..port(0.0)
    });
    let length = model.port_length_for(0, 45.0).expect("a length");
    model.ports[0].length = length;
    let hit = model
        .tunings()
        .iter()
        .any(|tuning| near(tuning.frequency, 45.0, 1e-9));
    assert!(hit, "{:?}", model.tunings());
    // The second port alone tunes higher than this already, and a high
    // frequency leaves the first no length.
    assert!(model.port_length_for(0, 400.0).is_err());
    assert!(model.port_length_for(7, 45.0).is_err());
}

#[test]
fn a_passive_radiator_tunes_and_has_its_notch() {
    let (driver, air, volume) = (woofer(), Air::default(), 0.015);
    let radiator = PassiveRadiator {
        mms: 0.045,
        cms: 0.9e-3,
        rms: 1e-6,
        sd: 0.0137,
        xmax: Some(0.008),
    };
    let mut model = single(driver, volume);
    model.radiators.push(MountedRadiator {
        radiator,
        front: Side::Outside,
        rear: Side::Chamber(0),
    });
    let air_spring = radiator.sd * radiator.sd * air.stiffness() / volume;
    let tuned = ((1.0 / radiator.cms + air_spring) / radiator.mms).sqrt() / TAU;
    let tunings = model.tunings();
    assert_eq!(tunings[0].mover, Mover::Radiator(0));
    assert!(near(tunings[0].frequency, tuned, 1e-9));
    // At its own resonance in free air it takes up all the box's air: no
    // sound comes out (Small 1974).
    let own = radiator.fs();
    let response = model
        .respond(&[own / 1.3, own, own * 1.3])
        .expect("a response");
    let levels = response.channels[0].levels(2.83);
    assert!(levels[1] < levels[0].min(levels[2]) - 40.0, "{levels:?}");
    // A mass for another tuning.
    let mass = model.radiator_mass_for(0, 40.0).expect("a mass");
    assert!(near(
        mass,
        (1.0 / radiator.cms + air_spring) / (TAU * 40.0).powi(2),
        1e-9
    ));
}

#[test]
fn a_band_pass_is_heard_by_its_port_alone() {
    let (driver, air) = (woofer(), Air::default());
    let (rear, front) = (0.010, 0.006);
    let mut model = single(driver, rear);
    model.chambers.push(chamber(front));
    model.drivers[0].front = Side::Chamber(1);
    model.ports.push(Port {
        from: Side::Chamber(1),
        ..port(0.05)
    });
    let radius = (1.96e-3 / PI).sqrt();
    let mass = 1.204 * (0.05 + (0.6133 + 8.0 / (3.0 * PI)) * radius) / 1.96e-3;
    let range = frequencies(20.0, 500.0, 12);
    let response = model.respond(&range).expect("a response");
    for (at, f) in range.iter().enumerate() {
        // The circuit by hand: the front chamber beside the port's mass.
        let jw = J * TAU * f;
        let air_of = |volume: f64| Complex::from(air.stiffness() / volume) / jw;
        let of_port = jw * mass;
        let together = of_port * air_of(front) / (of_port + air_of(front));
        let cone = jw * driver.mms
            + driver.rms
            + 1.0 / (jw * driver.cms)
            + (air_of(rear) + together) * (driver.sd * driver.sd);
        let current = 1.0 / (driver.bl * driver.bl / cone + driver.re);
        let flow = current * driver.bl / cone * driver.sd * together / of_port;
        let wanted = flow * J * f * 1.204;
        let found = response.channels[0].pressure[at];
        assert!((found - wanted).norm() < 1e-6 * wanted.norm(), "{f} Hz");
        assert_eq!(response.channels[0].driver_flow[0][at].norm(), 0.0);
    }
}

#[test]
fn two_drivers_in_series_and_in_parallel() {
    // Twice the box with two drivers is two boxes: in parallel the flow
    // doubles at half the impedance, in series it is that of one at twice.
    let one = single(woofer(), 0.012);
    let range = frequencies(20.0, 500.0, 6);
    let alone = one.respond(&range).expect("a response");
    for (parallel, flow, impedance) in [(true, 2.0, 0.5), (false, 1.0, 2.0)] {
        let mut two = single(woofer(), 0.024);
        two.drivers.push(two.drivers[0]);
        let both = vec![Wiring::Driver(0), Wiring::Driver(1)];
        two.channels[0].wiring = if parallel {
            Wiring::Parallel(both)
        } else {
            Wiring::Series(both)
        };
        let found = two.respond(&range).expect("a response");
        for at in 0..range.len() {
            let (a, b) = (&alone.channels[0], &found.channels[0]);
            assert!((b.pressure[at] - a.pressure[at] * flow).norm() < 1e-9 * b.pressure[at].norm());
            assert!((b.impedance[at] - a.impedance[at] * impedance).norm() < 1e-9);
        }
    }
    // Each on a channel of its own in one box: the still one is moved by the
    // other's air.
    let mut two = single(woofer(), 0.024);
    two.drivers.push(two.drivers[0]);
    two.channels.push(Channel {
        wiring: Wiring::Driver(1),
        source_resistance: 0.0,
    });
    let found = two.respond(&[40.0]).expect("a response");
    assert_eq!(found.channels.len(), 2);
    assert!(found.channels[0].excursion[1][0].norm() > 0.0);
    // A driver without a channel, or in two, is refused.
    two.channels.pop();
    assert!(two.respond(&[40.0]).is_err());
}

#[test]
fn the_loudest_level_has_its_limit() {
    let driver = woofer();
    let model = single(driver, 0.012);
    let response = model.respond(&[20.0, 2_000.0]).expect("a response");
    let channel = &response.channels[0];
    let loudest = model.loudest(channel);
    assert_eq!(loudest[0].limit, Limit::Excursion(0));
    let volts = 0.005 / (SQRT_2 * channel.excursion[0][0].norm());
    assert!(near(loudest[0].volts, volts, 1e-9));
    assert_eq!(loudest[1].limit, Limit::Power(0));
    // 50 W at 8 Ω.
    assert!(near(loudest[1].volts, 20.0, 1e-9));
    let wanted = channel.levels(20.0)[1];
    assert!((loudest[1].level - wanted).abs() < 1e-9);
}

/// A driver of such a total Q with a resonance of 40 Hz and a Vas of 30 l.
fn of_quality(qts: f64) -> Driver {
    let qms = 5.0;
    let values = DriverValues::new()
        .with(Quantity::Fs, 40.0)
        .with(Quantity::Qms, qms)
        .with(Quantity::Qes, 1.0 / (1.0 / qts - 1.0 / qms))
        .with(Quantity::Vas, 0.030)
        .with(Quantity::Sd, 0.0137)
        .with(Quantity::Re, 5.6);
    Driver::from_values(&values, &Air::default()).expect("a driver")
}

#[test]
fn the_flattest_vented_box_is_the_papers() {
    // Small 1973, without losses: Qt 0.383, h 1, α √2, 3 dB down at fs.
    let qt = 1.0 / (4.0 + 2.0 * SQRT_2).sqrt();
    let found = alignments(&of_quality(qt), &Air::default(), 0.0, 1e9);
    let vented = found.last().expect("a vented box");
    assert_eq!(vented.kind, AlignmentKind::VentedButterworth);
    assert!(near(vented.volume, 0.030 / SQRT_2, 1e-3), "{vented:?}");
    assert!(near(vented.resonance, 40.0, 1e-3));
    assert!(near(vented.lower_limit, 40.0, 5e-3));
    // The closed Butterworth box: Vas / ((0.7071 / Qts)² − 1), 3 dB down at
    // its resonance.
    let closed = found
        .iter()
        .find(|one| one.kind == AlignmentKind::ClosedButterworth)
        .expect("a closed box");
    assert!(near(closed.volume, 0.030 / (0.5 / (qt * qt) - 1.0), 1e-9));
    assert!(near(closed.resonance, 40.0 * SQRT_2.recip() / qt, 1e-9));
    assert!(near(closed.lower_limit, closed.resonance, 1e-9));
}

#[test]
fn the_suggested_boxes_are_flat() {
    let air = Air::default();
    for (qt, kind) in [
        (0.30, AlignmentKind::VentedQuasiButterworth),
        (0.45, AlignmentKind::VentedChebyshev),
    ] {
        let driver = of_quality(qt);
        let found = alignments(&driver, &air, 0.0, 7.0);
        let vented = found.last().expect("a vented box");
        assert_eq!(vented.kind, kind);
        let mut model = single(driver, vented.volume);
        model.chambers[0].losses.leak = Some(7.0);
        model.ports.push(port(0.1));
        model.ports[0].length = model
            .port_length_for(0, vented.resonance)
            .expect("a port's length");
        let range = frequencies(vented.lower_limit, 2_000.0, 48);
        let response = model.respond(&range).expect("a response");
        let levels = response.channels[0].levels(2.83);
        let reference = reference(&driver);
        assert!((levels[0] - reference + 3.0103).abs() < 0.05, "{kind:?}");
        let most = levels.iter().fold(f64::MIN, |m, v| m.max(*v)) - reference;
        assert!((most - vented.ripple).abs() < 0.05, "{kind:?}: {most}");
        assert!(vented.ripple < 1.2);
    }
    // A driver whose Q is over a box's own has no such box.
    let found = alignments(&of_quality(0.75), &air, 0.0, 7.0);
    assert!(
        found
            .iter()
            .all(|one| one.kind != AlignmentKind::ClosedButterworth)
    );
}

#[test]
fn a_filled_box_is_larger_and_lossier() {
    // The air of a fibrous filling is squeezed at a steady temperature at
    // low frequencies: the box counts as up to 1.4 times as large.
    let mut model = single(woofer(), 0.012);
    let empty = model.respond(&[30.0, 60.0]).expect("a response");
    model.chambers[0].filling = Some(mitcad_acoustics::Filling {
        share: 1.0,
        flow_resistivity: mitcad_acoustics::usual::WOOL,
    });
    let filled = model.respond(&[30.0, 60.0]).expect("a response");
    let ratio =
        filled.channels[0].excursion[0][0].norm() / empty.channels[0].excursion[0][0].norm();
    assert!((1.0..1.4).contains(&ratio), "{ratio}");
    model.chambers[0].filling = Some(mitcad_acoustics::Filling {
        share: 1.2,
        flow_resistivity: 5_000.0,
    });
    assert!(model.respond(&[30.0]).is_err());
}
