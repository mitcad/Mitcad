// SPDX-License-Identifier: MIT
//! The bundled materials' values against published ones: each expected
//! number is its source's (docs/material-values.md and
//! third_party/material-properties/README.md, "Corrected values"), not read
//! from MitCad's files.

use crate::material::built_in_material;

use crate::material_dataset::{entries, entry, own_entries, own_entry};

/// An entry's value of a property, in the model's unit.
fn value(id: &str, key: &str) -> f64 {
    entry(id)
        .or_else(|| own_entry(id))
        .unwrap_or_else(|| panic!("{id} is no entry"))
        .properties
        .get(key)
        .unwrap_or_else(|| panic!("{id} has no {key}"))
}

/// The value is the published one within a share of it.
fn near(id: &str, key: &str, published: f64, share: f64) {
    let value = value(id, key);
    assert!(
        (value - published).abs() <= share * published,
        "{id}: {key} {value} instead of {published}"
    );
}

/// The ductile irons' Young's moduli, 24.5 million psi (169 GPa) and grade
/// 120-90-02's 23.8 (164 GPa), as the open tables of these alloys give them:
/// the source dataset had a tenth.
#[test]
fn ductile_irons_are_as_stiff_as_published() {
    for grade in ["60-40-18", "65-45-12", "80-55-06", "100-70-03"] {
        let id = format!("castiron/astm_a536/grade_{grade}");
        near(&id, "youngs_modulus", 169_000.0, 0.002);
    }
    near(
        "castiron/astm_a536/grade_120-90-02",
        "youngs_modulus",
        164_100.0,
        0.002,
    );
}

/// HY-80 is as stiff as other steels: 205 GPa. The source dataset had a
/// tenth.
#[test]
fn hy_80_is_as_stiff_as_steel() {
    near(
        "lowalloysteel/hy-80/default",
        "youngs_modulus",
        205_000.0,
        0.002,
    );
}

/// Annealed 90/10 copper-nickel breaks at 38 ksi (262 MPa); the source
/// dataset had ten times that. Both tempers' modulus is 18 million psi
/// (124 GPa).
#[test]
fn copper_nickel_90_10_has_its_published_strength_and_stiffness() {
    near(
        "copper/90_10_copper-nickel/annealed",
        "tensile_strength",
        262.0,
        0.001,
    );
    for temper in ["annealed", "cold_worked"] {
        let id = format!("copper/90_10_copper-nickel/{temper}");
        near(&id, "youngs_modulus", 124_100.0, 0.001);
    }
}

/// Grade 60-40-18's name is its 60 ksi tensile strength, 40 ksi (276 MPa)
/// yield strength and 18 % elongation.
#[test]
fn ductile_iron_60_40_18_yields_as_its_name_says() {
    let id = "castiron/astm_a536/grade_60-40-18";
    near(id, "tensile_strength", 413.7, 0.001);
    near(id, "yield_strength", 275.8, 0.001);
    near(id, "elongation", 18.0, 1e-9);
}

/// The least tensile strengths ASTM B209M allows: 215 MPa for 5052-H32 (at
/// most 265), 305 MPa for 5083-H32 (at most 385).
#[test]
fn aluminum_tempers_have_their_least_tensile_strength() {
    near("aluminum/5052/h32", "tensile_strength", 215.0, 0.01);
    near("aluminum/5083/h32", "tensile_strength", 305.0, 0.01);
}

/// Gray iron grows 10.8 µm/(m·°C) and conducts 52 W/(m·K), the built-in Cast
/// Iron too.
#[test]
fn gray_iron_expands_and_conducts_as_published() {
    for grade in ["g1800", "g2500", "g3000", "g3500", "g4000"] {
        let id = format!("castiron/astm_a159/{grade}");
        near(&id, "thermal_expansion", 10.8, 1e-9);
        near(&id, "thermal_conductivity", 52.0, 1e-9);
    }
    let built_in = &built_in_material("cast_iron").unwrap().properties;
    assert_eq!(built_in.thermal_expansion, Some(10.8));
    assert_eq!(built_in.thermal_conductivity, Some(52.0));
}

/// What the materials of a family can have, in the model's units, lowest and
/// highest: handbooks' ranges, wide enough for every alloy of the family and
/// too narrow for a value ten times wrong.
struct Family {
    /// The start of its entries' ids.
    ids: &'static str,
    density: (f64, f64),
    /// By the properties of [`RANGED`], in its order.
    ranges: [(f64, f64); 5],
    tensile_over_yield: (f64, f64),
}

const RANGED: [&str; 5] = [
    "youngs_modulus",
    "poissons_ratio",
    "thermal_expansion",
    "thermal_conductivity",
    "specific_heat",
];

const FAMILIES: [Family; 19] = [
    Family {
        ids: "aluminum/",
        density: (2.63, 2.85),
        ranges: [
            (68e3, 74e3),
            (0.32, 0.35),
            (22.0, 24.5),
            (110.0, 240.0),
            (850.0, 970.0),
        ],
        tensile_over_yield: (1.0, 2.2),
    },
    Family {
        ids: "carbonsteel/",
        density: (7.75, 7.9),
        ranges: [
            (190e3, 212e3),
            (0.27, 0.33),
            (10.5, 13.5),
            (42.0, 66.0),
            (430.0, 500.0),
        ],
        tensile_over_yield: (1.0, 2.0),
    },
    Family {
        ids: "lowalloysteel/",
        density: (7.7, 7.9),
        ranges: [
            (190e3, 212e3),
            (0.27, 0.33),
            (10.5, 13.5),
            (35.0, 55.0),
            (430.0, 500.0),
        ],
        tensile_over_yield: (1.0, 2.0),
    },
    Family {
        ids: "castiron/astm_a159/",
        density: (6.9, 7.35),
        ranges: [
            (66e3, 145e3),
            (0.21, 0.30),
            (9.5, 12.5),
            (38.0, 60.0),
            (440.0, 550.0),
        ],
        tensile_over_yield: (1.0, 9.0),
    },
    Family {
        ids: "castiron/astm_a536/",
        density: (7.0, 7.2),
        ranges: [
            (155e3, 180e3),
            (0.26, 0.31),
            (10.5, 13.0),
            (30.0, 40.0),
            (440.0, 550.0),
        ],
        tensile_over_yield: (1.0, 2.0),
    },
    Family {
        ids: "copper/",
        density: (7.4, 9.0),
        ranges: [
            (105e3, 160e3),
            (0.27, 0.36),
            (16.0, 19.0),
            (25.0, 400.0),
            (370.0, 450.0),
        ],
        tensile_over_yield: (1.0, 3.5),
    },
    Family {
        ids: "nickelalloys/",
        density: (8.0, 9.0),
        ranges: [
            (175e3, 220e3),
            (0.27, 0.33),
            (11.0, 15.0),
            (9.0, 25.0),
            (370.0, 450.0),
        ],
        tensile_over_yield: (1.0, 3.5),
    },
    Family {
        ids: "stainlesssteel/",
        density: (7.6, 8.05),
        ranges: [
            (190e3, 205e3),
            (0.26, 0.32),
            (9.5, 18.0),
            (13.0, 30.0),
            (410.0, 510.0),
        ],
        tensile_over_yield: (1.0, 3.2),
    },
    Family {
        ids: "titanium/",
        density: (4.4, 4.55),
        ranges: [
            (100e3, 120e3),
            (0.30, 0.37),
            (8.0, 10.0),
            (6.0, 22.0),
            (500.0, 600.0),
        ],
        tensile_over_yield: (1.0, 1.5),
    },
    Family {
        ids: "3dprinting/",
        density: (1.0, 1.35),
        ranges: [
            (1e3, 4e3),
            (0.33, 0.42),
            (55.0, 110.0),
            (0.1, 0.35),
            (1000.0, 2200.0),
        ],
        tensile_over_yield: (1.0, 2.0),
    },
    Family {
        ids: "wood/",
        density: (0.3, 0.9),
        ranges: [
            (7e3, 20e3),
            (0.3, 0.35),
            (3.0, 5.0),
            (0.08, 0.25),
            (1200.0, 2000.0),
        ],
        tensile_over_yield: (1.0, 2.0),
    },
    // The European grades (mitcad#7235).
    Family {
        ids: "en_steel/",
        density: (7.7, 7.9),
        ranges: [
            (200e3, 215e3),
            (0.27, 0.31),
            (10.5, 13.5),
            (33.0, 66.0),
            (430.0, 500.0),
        ],
        tensile_over_yield: (1.0, 2.0),
    },
    Family {
        ids: "en_stainless/",
        density: (7.6, 8.05),
        ranges: [
            (190e3, 222e3),
            (0.26, 0.32),
            (9.5, 18.0),
            (13.0, 30.0),
            (410.0, 510.0),
        ],
        tensile_over_yield: (1.0, 3.2),
    },
    Family {
        ids: "en_castiron/en-gjl-",
        density: (6.9, 7.35),
        ranges: [
            (66e3, 145e3),
            (0.21, 0.30),
            (9.5, 12.5),
            (38.0, 60.0),
            (440.0, 550.0),
        ],
        tensile_over_yield: (1.0, 9.0),
    },
    Family {
        ids: "en_castiron/en-gjs-",
        density: (7.0, 7.2),
        ranges: [
            (155e3, 180e3),
            (0.26, 0.31),
            (10.5, 13.0),
            (30.0, 40.0),
            (440.0, 550.0),
        ],
        tensile_over_yield: (1.0, 2.0),
    },
    Family {
        ids: "en_aluminum/",
        density: (2.63, 2.85),
        ranges: [
            (68e3, 76e3),
            (0.32, 0.35),
            (21.0, 24.5),
            (110.0, 240.0),
            (850.0, 970.0),
        ],
        tensile_over_yield: (1.0, 2.3),
    },
    Family {
        ids: "en_copper/",
        density: (8.3, 9.0),
        ranges: [
            (90e3, 135e3),
            (0.3, 0.38),
            (16.0, 21.0),
            (45.0, 400.0),
            (360.0, 450.0),
        ],
        tensile_over_yield: (1.0, 3.5),
    },
    // From polyolefins, lighter than water, to a fluoropolymer; from soft
    // plastics to one filled with glass.
    Family {
        ids: "en_plastic/",
        density: (0.88, 2.25),
        ranges: [
            (400.0, 12e3),
            (0.3, 0.48),
            (20.0, 220.0),
            (0.1, 0.5),
            (900.0, 2300.0),
        ],
        tensile_over_yield: (1.0, 2.0),
    },
    // Along the grain.
    Family {
        ids: "en_timber/",
        density: (0.35, 0.5),
        ranges: [
            (9e3, 15e3),
            (0.3, 0.5),
            (3.0, 6.0),
            (0.1, 0.3),
            (1200.0, 2000.0),
        ],
        tensile_over_yield: (1.0, 2.0),
    },
];

/// Every value of the dataset's metals, plastics, printing materials and woods is one
/// its family can have: a slip of a decimal place fails here.
#[test]
fn every_value_is_one_its_family_can_have() {
    let mut checked = 0;
    let mut outside = Vec::new();
    for row in entries() {
        let id = row.id.as_deref().unwrap();
        let Some(family) = FAMILIES.iter().find(|f| id.starts_with(f.ids)) else {
            assert!(id.starts_with("panel/"), "{id} is of no family");
            continue;
        };
        let properties = &row.properties;
        let mut check = |what: &str, value: Option<f64>, (low, high): (f64, f64)| {
            let Some(value) = value else { return };
            checked += 1;
            if !(low..=high).contains(&value) {
                outside.push(format!("{id}: {what} {value}, not {low} to {high}"));
            }
        };
        check("density", row.density, family.density);
        for (key, range) in RANGED.into_iter().zip(family.ranges) {
            check(key, properties.get(key), range);
        }
        let ratio = properties
            .tensile_strength
            .zip(properties.yield_strength)
            .map(|(tensile, yields)| tensile / yields);
        check(
            "tensile strength over yield strength",
            ratio,
            family.tensile_over_yield,
        );
    }
    assert!(outside.is_empty(), "{}", outside.join("\n"));
    assert!(checked > 1000, "{checked} values");
    // MitCad's own entries behind built-in materials: the metals.
    for (id, modulus, expansion) in [
        ("copper", (110e3, 130e3), (16.0, 18.0)),
        ("brass", (100e3, 125e3), (18.0, 21.0)),
    ] {
        let row = own_entries()
            .iter()
            .find(|r| r.id.as_deref() == Some(id))
            .unwrap();
        let has = |key: &str, (low, high): (f64, f64)| {
            let value = row.properties.get(key).unwrap();
            assert!((low..=high).contains(&value), "{id}: {key} {value}");
        };
        has("youngs_modulus", modulus);
        has("thermal_expansion", expansion);
    }
}

/// The least strengths EN 10025-2 and EN 10149-2 name their steels by, up to
/// 16 mm, and the tensile strengths beside them.
#[test]
fn european_structural_steels_yield_as_their_names_say() {
    for (grade, yields, tensile) in [
        ("s235jr", 235.0, 360.0),
        ("s275jr", 275.0, 410.0),
        ("s355j2", 355.0, 470.0),
        ("s355mc", 355.0, 430.0),
        ("s420mc", 420.0, 480.0),
        ("s500mc", 500.0, 550.0),
        ("s700mc", 700.0, 750.0),
        ("p235gh", 235.0, 360.0),
        ("p265gh", 265.0, 410.0),
    ] {
        let id = format!("en_steel/{grade}");
        near(&id, "yield_strength", yields, 1e-9);
        near(&id, "tensile_strength", tensile, 1e-9);
    }
}

/// The cast irons' names are their least tensile strength and, the ductile
/// ones', their elongation; the copper alloys' tempers (R250) the least
/// tensile strength.
#[test]
fn european_cast_irons_and_copper_tempers_are_as_their_names_say() {
    for (id, tensile) in [
        ("en_castiron/en-gjl-200", 200.0),
        ("en_castiron/en-gjl-250", 250.0),
        ("en_castiron/en-gjs-400-15", 400.0),
        ("en_castiron/en-gjs-500-7", 500.0),
        ("en_copper/cw004a/r250", 250.0),
        ("en_copper/cw614n/r430", 430.0),
        ("en_copper/cw508l/r350", 350.0),
        ("en_copper/cw453k/r450", 450.0),
    ] {
        near(id, "tensile_strength", tensile, 1e-9);
    }
    near("en_castiron/en-gjs-400-15", "elongation", 15.0, 1e-9);
    near("en_castiron/en-gjs-500-7", "elongation", 7.0, 1e-9);
}

/// Timber's values are along the grain, where EN 338 gives C24 a mean
/// modulus of 11 000 MPa and a characteristic tensile strength of 14.5 MPa,
/// and EN 14080 gives GL24h 11 500 and 19.2 (across the grain: about a
/// thirtieth); both say so.
#[test]
fn european_timber_is_along_the_grain() {
    for (id, modulus, tensile) in [
        ("en_timber/c24", 11_000.0, 14.5),
        ("en_timber/gl24h", 11_500.0, 19.2),
    ] {
        near(id, "youngs_modulus", modulus, 1e-9);
        near(id, "tensile_strength", tensile, 1e-9);
        let reference = entry(id).unwrap().reference.as_ref().unwrap();
        let grade = reference.grade.as_deref().unwrap();
        assert!(grade.contains("along the grain"), "{id}: {grade}");
    }
}

/// mitcad#7998: a box of any of the panels can be analysed: each has its
/// stiffness and its loss factor, each with a source, and the loss factors
/// are the panel paper's (its Table 3, loss modulus over storage modulus,
/// the mean of four thicknesses).
#[test]
fn every_panel_has_a_stiffness_and_a_loss_factor_with_a_source() {
    use crate::material_dataset::supplement_source;
    let mut panels = 0;
    for row in entries() {
        let id = row.id.as_deref().unwrap();
        if !id.starts_with("panel/") {
            continue;
        }
        panels += 1;
        for key in ["youngs_modulus", "poissons_ratio", "loss_factor"] {
            assert!(row.properties.get(key).is_some(), "{id} has no {key}");
            assert!(supplement_source(key, id).is_some(), "{id}: {key}");
        }
    }
    assert_eq!(panels, 7);
    // Loss and storage moduli in MPa.
    let mean = |boards: [(f64, f64); 4]| {
        boards
            .iter()
            .map(|(loss, stored)| loss / stored)
            .sum::<f64>()
            / 4.0
    };
    let chipboard = [
        (113.65, 2834.97),
        (80.55, 3631.88),
        (70.01, 2327.62),
        (54.09, 2637.88),
    ];
    let mdf = [
        (100.90, 3358.80),
        (124.90, 4405.44),
        (112.19, 5297.37),
        (83.59, 3871.71),
    ];
    let plywood = [
        (80.31, 3568.06),
        (48.68, 3256.64),
        (59.07, 4584.77),
        (64.48, 4758.05),
    ];
    near("panel/chipboard", "loss_factor", mean(chipboard), 0.01);
    near("panel/mdf_raw", "loss_factor", mean(mdf), 0.01);
    near("panel/plywood_birch", "loss_factor", mean(plywood), 0.01);
}
