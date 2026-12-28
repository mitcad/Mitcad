// SPDX-License-Identifier: MIT
//! Rib keys and body numbers: `docs/wings.md` says both.

use mitcad_wing::keys::BodyOf;
use mitcad_wing::{Boundary, RibKey, RibOrigin};

#[test]
fn keys_and_numbers_go_both_ways() {
    let cases = [
        ("r1:root", 1_000_000),
        ("r1:tip", 1_000_001),
        ("r1:root+", 1_000_400),
        ("r1:tip+", 1_000_401),
        ("r2:p1", 2_001_000),
        ("r1:p1+", 1_001_400),
        ("r1:p1.3", 1_001_003),
        ("r1:p1.3:m", 1_501_003),
        ("r12:p499.399", 12_499_399),
        ("r1:x1", 1_000_011),
        ("r1:x389:m", 1_500_399),
        ("r999:p2+:m", 999_502_400),
    ];
    for (text, number) in cases {
        let key: RibKey = text.parse().unwrap();
        assert_eq!(key.to_string(), text);
        assert_eq!(BodyOf::Rib(key).number(), Ok(number), "{text}");
        assert_eq!(BodyOf::from_number(number), Some(BodyOf::Rib(key)));
    }
    let key: RibKey = "r4:p2.7+:m".parse().unwrap();
    let parts = RibKey {
        group: 4,
        origin: RibOrigin::Inside { panel: 2, n: 7 },
        second: true,
        mirrored: true,
    };
    assert_eq!(key, parts);
}

#[test]
fn spars_have_numbers_too() {
    let spar = |spar, panel, mirrored| BodyOf::Spar {
        spar,
        panel,
        mirrored,
    };
    for (body, number) in [
        (BodyOf::Joined, 0),
        (spar(1, 0, false), 1000),
        (spar(3, 2, true), 503_002),
        (spar(499, 499, false), 499_499),
    ] {
        assert_eq!(body.number(), Ok(number));
        assert_eq!(BodyOf::from_number(number), Some(body));
    }
    assert!(spar(500, 0, false).number().is_err());
    assert!(spar(1, 500, false).number().is_err());
}

#[test]
fn what_is_no_rib_is_refused() {
    for text in [
        "",
        "r1",
        "r1:",
        "r0:root",
        "r01:root",
        "r1000:root",
        "1:root",
        "r1:p",
        "r1:p0",
        "r1:p1.0",
        "r1:p1.400",
        "r1:x390",
        "r1:p1:m+",
        "r1:p1 ",
        "r1:p+1",
        "r1:Root",
    ] {
        assert!(text.parse::<RibKey>().is_err(), "'{text}'");
    }
    // No body has these: a panel without a spar, an extra rib without a
    // number.
    for number in [5, 500_000, 1_000_005] {
        assert_eq!(BodyOf::from_number(number), None);
    }
    let group = RibKey {
        group: 1000,
        origin: RibOrigin::Boundary(Boundary::Root),
        second: false,
        mirrored: false,
    };
    assert!(BodyOf::Rib(group).number().is_err());
}

#[test]
fn a_key_is_for_both_halves_unless_it_names_one() {
    let key = |text: &str| text.parse::<RibKey>().unwrap();
    assert!(key("r1:p1.3").covers(&key("r1:p1.3")));
    assert!(key("r1:p1.3").covers(&key("r1:p1.3:m")));
    assert!(key("r1:p1.3:m").covers(&key("r1:p1.3:m")));
    assert!(!key("r1:p1.3:m").covers(&key("r1:p1.3")));
    assert!(!key("r1:p1").covers(&key("r1:p1+")));
}
