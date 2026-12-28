// SPDX-License-Identifier: MIT
use super::*;

fn end_mill(d: f64, flutes: u32, flute_length: f64) -> CalcTool {
    CalcTool {
        kind: CalcToolKind::EndMill,
        diameter: d,
        flutes,
        flute_length,
        material: Some(CutterMaterial::Carbide),
    }
}

fn haas() -> CalcMachine {
    CalcMachine {
        min_rpm: 0.0,
        max_rpm: 10_000.0,
        max_feed: 15_000.0,
        power_kw: Some(7.5),
        rigidity: Some(Rigidity::Medium),
    }
}

fn slow_bt50() -> CalcMachine {
    CalcMachine {
        min_rpm: 0.0,
        max_rpm: 1_500.0,
        max_feed: 15_000.0,
        power_kw: Some(11.0),
        rigidity: Some(Rigidity::Heavy),
    }
}

fn router() -> CalcMachine {
    CalcMachine {
        min_rpm: 6_000.0,
        max_rpm: 24_000.0,
        max_feed: 6_000.0,
        power_kw: Some(2.2),
        rigidity: Some(Rigidity::Router),
    }
}

fn ask(material: WorkMaterial, tool: CalcTool, machine: CalcMachine, cut: CutKind) -> CalcRequest {
    CalcRequest {
        material,
        tool,
        machine,
        cut,
        stepover: None,
        stepdown: None,
        shop: None,
        coolant: Coolant::Flood,
    }
}

fn near(a: f64, b: f64, tol: f64) -> bool {
    (a - b).abs() <= tol
}

#[test]
fn every_material_has_its_row_and_word() {
    for m in WorkMaterial::ALL {
        assert_eq!(m.row().material, m);
        assert_eq!(WorkMaterial::from_word(m.word()), Some(m));
        let r = m.row();
        assert!(
            r.carbide.vc > r.hss.vc && r.carbide.fz10 >= r.hss.fz10,
            "{m:?}"
        );
    }
    assert_eq!(TABLE.len(), WorkMaterial::ALL.len());
    assert_eq!(WorkMaterial::from_word("unobtainium"), None);
    // The shop's own carbide numbers in steel.
    assert_eq!(WorkMaterial::Steel1040.row().carbide.vc, 150.0);
    assert_eq!(WorkMaterial::Steel4140.row().carbide.vc, 130.0);
    // HSS / HSS-Co drills: 30 soft steel, 23 4140, 10 stainless, 8 titanium,
    // 20 gray cast iron, 40 the rest.
    for m in WorkMaterial::ALL {
        let want = match m {
            WorkMaterial::Steel1040 => 30.0,
            WorkMaterial::Steel4140 => 23.0,
            WorkMaterial::Stainless304 | WorkMaterial::Stainless316 => 10.0,
            WorkMaterial::Titanium6Al4V => 8.0,
            WorkMaterial::CastIronGray => 20.0,
            _ => 40.0,
        };
        assert_eq!(m.row().hss_drill_vc, want, "{m:?}");
    }
    // The file word is the word, for every material.
    for m in WorkMaterial::ALL {
        assert_eq!(
            serde_json::to_value(m).unwrap(),
            serde_json::json!(m.word())
        );
    }
}

#[test]
fn thinning_and_chip_scale() {
    assert_eq!(thinning(0.5), 1.0);
    assert_eq!(thinning(1.0), 1.0);
    assert!(near(thinning(0.25), 1.0 / 0.75_f64.sqrt(), 1e-12));
    // Held at twice the feed for a very light stepover.
    assert_eq!(thinning(0.05), 2.0);
    assert_eq!(thinning(0.001), 2.0);
    let steel = WorkMaterial::Steel1040;
    assert!(near(chip_scale(steel, 10.0), 1.0, 1e-12));
    assert!(near(chip_scale(steel, 6.0), 0.6, 1e-12));
    assert!(near(chip_scale(steel, 50.0), 1.7, 1e-12));
    assert!(near(chip_scale(WorkMaterial::Mdf, 6.0), 0.65, 1e-12));
    assert_eq!(chip_scale(steel, 0.0), 0.0);
    assert_eq!(chip_scale(steel, f64::NAN), 0.0);
    // Never falls as the tool grows.
    let mut last = 0.0;
    for i in 1..700 {
        let s = chip_scale(steel, f64::from(i) * 0.1);
        assert!(s >= last);
        last = s;
    }
}

/// Haas VF3 (medium, 10,000 rpm, 7.5 kW), 10 mm 3-flute carbide, 6061,
/// Adaptive (design §5a).
#[test]
fn a_haas_adaptive_in_6061() {
    let r = calculate(&ask(
        WorkMaterial::Aluminium6061,
        end_mill(10.0, 3, 25.0),
        haas(),
        CutKind::Adaptive,
    ))
    .unwrap();
    // 300,000 / (pi x 10) = 9,549 rpm, rounded down to 9,540.
    assert_eq!(r.spindle_rpm, 9_540.0);
    // ae 12 % of D: the chip thins, the feed rises x1.539.
    let raise = 1.0 / (2.0 * (0.12_f64 - 0.0144).sqrt());
    assert!(near(r.feed, (0.07 * raise * 3.0 * 9_540.0).floor(), 0.0));
    assert!(near(r.feed, 3_082.0, 1.0));
    assert_eq!(r.plunge_feed, (r.feed * 0.3).floor());
    // The whole 25 mm flute (at most 3 x D) at the light stepover.
    assert_eq!(r.stepdown, Some(25.0));
    assert_eq!(r.stepover, Some(1.2));
    assert!(near(r.vc, 299.7, 0.05));
    let kw = r.power_kw.unwrap();
    assert!(kw > 3.0 && kw < 4.0, "{kw}"); // 3.5 kW of the 7.5
    assert!(r.notes.is_empty(), "{:?}", r.notes);
}

/// The slow BT50 (heavy, 1,500 rpm): a 10 mm tool can't reach 120 m/min
/// in 1040, so the rpm is capped and the feed follows, said in words.
#[test]
fn the_slow_bt50_caps_the_speed_and_the_feed_follows() {
    let r = calculate(&ask(
        WorkMaterial::Steel1040,
        end_mill(10.0, 4, 25.0),
        slow_bt50(),
        CutKind::Slot,
    ))
    .unwrap();
    assert_eq!(r.spindle_rpm, 1_500.0);
    assert_eq!(r.feed, 300.0); // 0.05 x 4 x 1500
    assert_eq!(r.stepdown, Some(7.5));
    assert_eq!(r.stepover, None);
    assert!(near(r.vc, 47.1, 0.05));
    assert_eq!(r.chip_load, 0.05);
    assert_eq!(
        r.notes,
        vec![
            "1,500 rpm is the machine's top speed: this 10 mm tool runs at 47 m/min instead of 150; the feed follows."
                .to_string()
        ]
    );
    assert!(r.power_kw.unwrap() < 0.8 * 11.0);
}

#[test]
fn a_face_mill_on_the_bt50() {
    let tool = CalcTool {
        kind: CalcToolKind::FaceMill,
        diameter: 50.0,
        flutes: 5,
        flute_length: 6.0,
        material: Some(CutterMaterial::Insert),
    };
    let r = calculate(&ask(
        WorkMaterial::Steel1040,
        tool,
        slow_bt50(),
        CutKind::Face,
    ))
    .unwrap();
    // 150,000 / (pi x 50) = 955 rpm, under the cap: 950.
    assert_eq!(r.spindle_rpm, 950.0);
    // A big tool takes a thicker chip: 0.05 x 1.7.
    assert!(near(r.feed, 404.0, 1.0), "{}", r.feed);
    assert_eq!(r.stepover, Some(35.0));
    assert_eq!(r.stepdown, Some(3.0));
    assert!(r.notes.is_empty(), "{:?}", r.notes);
    assert_eq!(
        calculate(&ask(
            WorkMaterial::Steel1040,
            tool,
            slow_bt50(),
            CutKind::Slot
        ))
        .unwrap_err(),
        "A face mill is calculated for facing."
    );
    assert_eq!(
        calculate(&ask(WorkMaterial::Mdf, tool, router(), CutKind::Face)).unwrap_err(),
        "A face mill is not calculated for wood."
    );
}

#[test]
fn a_router_in_mdf_meets_its_fastest_feed() {
    let r = calculate(&ask(
        WorkMaterial::Mdf,
        end_mill(6.0, 2, 22.0),
        router(),
        CutKind::Slot,
    ))
    .unwrap();
    // 400,000 / (pi x 6) = 21,221 rpm.
    assert_eq!(r.spindle_rpm, 21_220.0);
    // 0.25 x 0.65 x 2 x 21,220 = 6,896 mm/min: over the machine's 6,000.
    assert_eq!(r.feed, 6_000.0);
    assert_eq!(r.plunge_feed, 3_000.0);
    assert_eq!(r.stepdown, Some(1.5));
    assert_eq!(
        r.notes,
        vec![
            "6,000 mm/min is the machine's fastest feed: the chip is thinner than the table's."
                .to_string()
        ]
    );
    assert!(r.chip_load < 0.1625);
}

#[test]
fn a_big_tool_under_a_routers_slowest_speed_says_it_wears() {
    let r = calculate(&ask(
        WorkMaterial::Steel1040,
        end_mill(12.0, 3, 30.0),
        router(),
        CutKind::SideCut,
    ))
    .unwrap();
    assert_eq!(r.spindle_rpm, 6_000.0);
    assert!(r.notes[0].starts_with(
        "6,000 rpm is the machine's slowest speed: this 12 mm tool runs at 226 m/min instead of 150"
    ));
}

#[test]
fn thousands_are_written_with_a_comma() {
    let machine = CalcMachine {
        max_rpm: 12_000.0,
        ..haas()
    };
    let r = calculate(&ask(
        WorkMaterial::Aluminium6061,
        end_mill(6.0, 3, 20.0),
        machine,
        CutKind::Slot,
    ))
    .unwrap();
    assert_eq!(r.spindle_rpm, 12_000.0);
    assert!(r.notes[0].starts_with("12,000 rpm is the machine's top speed"));
}

#[test]
fn a_taps_feed_is_its_pitch_times_the_speed() {
    let tap = CalcTool {
        kind: CalcToolKind::Tap { pitch: 1.25 },
        diameter: 8.0,
        flutes: 3,
        flute_length: 15.0,
        material: Some(CutterMaterial::Hss),
    };
    let r = calculate(&ask(WorkMaterial::Steel1040, tap, haas(), CutKind::Hole)).unwrap();
    // 10,000 / (pi x 8) = 398 rpm: 390.
    assert_eq!(r.spindle_rpm, 390.0);
    assert_eq!(r.feed, 1.25 * 390.0);
    assert_eq!(r.plunge_feed, r.feed);
    assert_eq!(r.chip_load, 1.25);
    assert_eq!(r.stepdown, None);
    assert_eq!(r.power_kw, None);
    // A router can't run that slowly: refused, never a wrong feed.
    let e = calculate(&ask(WorkMaterial::Steel1040, tap, router(), CutKind::Hole)).unwrap_err();
    assert!(
        e.starts_with("This tap should run at 398 rpm, under the machine's slowest speed"),
        "{e}"
    );
}

#[test]
fn a_drill_pecks_by_the_material() {
    let drill = CalcTool {
        kind: CalcToolKind::Drill,
        diameter: 10.0,
        flutes: 2,
        flute_length: 40.0,
        material: Some(CutterMaterial::Carbide),
    };
    let r = calculate(&ask(WorkMaterial::Steel1040, drill, haas(), CutKind::Hole)).unwrap();
    // Carbide drilling at 70 % of 150 m/min: 105,000 / (pi x 10) = 3,342 rpm.
    assert_eq!(r.spindle_rpm, 3_340.0);
    assert_eq!(r.feed, (0.2_f64 * 3_340.0).floor());
    assert_eq!(r.stepdown, Some(10.0));
    assert!(r.power_kw.unwrap() > 0.0);
    let r = calculate(&ask(
        WorkMaterial::Stainless304,
        drill,
        haas(),
        CutKind::Hole,
    ))
    .unwrap();
    assert_eq!(r.stepdown, Some(7.5));
    let spot = CalcTool {
        kind: CalcToolKind::SpotDrill,
        ..drill
    };
    let s = calculate(&ask(WorkMaterial::Steel1040, spot, haas(), CutKind::Hole)).unwrap();
    assert_eq!(s.feed, (0.1_f64 * 3_340.0).floor());
    assert_eq!(s.stepdown, None);
    // HSS and HSS-Co drills at the shop's drilling speed, the same for
    // both: 23 m/min in 4140 is 23,000 / (pi x 10) = 732 rpm; a reamer at
    // half of it.
    for cutter in [CutterMaterial::Hss, CutterMaterial::Cobalt] {
        let hss = CalcTool {
            material: Some(cutter),
            ..drill
        };
        let r = calculate(&ask(WorkMaterial::Steel4140, hss, haas(), CutKind::Hole)).unwrap();
        assert_eq!(r.spindle_rpm, 730.0, "{cutter:?}");
        let r = calculate(&ask(
            WorkMaterial::Aluminium6061,
            hss,
            haas(),
            CutKind::Hole,
        ))
        .unwrap();
        assert_eq!(r.spindle_rpm, 1_270.0, "{cutter:?}");
        let reamer = CalcTool {
            kind: CalcToolKind::Reamer,
            ..hss
        };
        let r = calculate(&ask(WorkMaterial::Steel1040, reamer, haas(), CutKind::Hole)).unwrap();
        assert_eq!(r.spindle_rpm, 470.0, "{cutter:?}");
    }
    let e = calculate(&ask(WorkMaterial::Hardwood, drill, router(), CutKind::Hole)).unwrap_err();
    assert_eq!(
        e,
        "Holes in Hardwood are not in the table: give the speeds by hand."
    );
}

#[test]
fn a_small_spindle_cuts_the_stepdown_back() {
    let machine = CalcMachine {
        power_kw: Some(1.0),
        ..haas()
    };
    let r = calculate(&ask(
        WorkMaterial::Steel1040,
        end_mill(16.0, 4, 40.0),
        machine,
        CutKind::Slot,
    ))
    .unwrap();
    assert!(r.stepdown.unwrap() < 8.0, "{:?}", r.stepdown);
    assert!(r.power_kw.unwrap() <= 0.8 + 1e-6, "{:?}", r.power_kw);
    assert!(
        r.notes
            .iter()
            .any(|n| n.starts_with("The stepdown is cut back to")
                && n.ends_with("to stay within the spindle's 1 kW."))
    );
    // The operation's own stepdown is kept: the feed comes down instead.
    let mut own = ask(
        WorkMaterial::Steel1040,
        end_mill(16.0, 4, 40.0),
        machine,
        CutKind::Slot,
    );
    own.stepdown = Some(8.0);
    let r2 = calculate(&own).unwrap();
    assert_eq!(r2.stepdown, Some(8.0));
    // Both come down to the same power: by the same share, the stepdown
    // rounded to 0.1 mm and the feeds to 1 mm/min.
    let (feed, stepdown) = (r2.feed / r.feed, r.stepdown.unwrap() / 8.0);
    assert!(
        r2.feed < r.feed && (feed - stepdown).abs() <= 0.1 / 8.0 + 2.0 / r.feed,
        "the feed to {feed}, the stepdown to {stepdown}"
    );
    assert!(
        r2.notes
            .iter()
            .any(|n| n == "The feed is cut back to stay within the spindle's 1 kW.")
    );
    assert!(r2.power_kw.unwrap() <= 0.8 + 1e-6);
}

#[test]
fn the_stepdown_is_held_at_the_flutes() {
    // A side cut's 1.5 x D is deeper than 12 mm flutes.
    let r = calculate(&ask(
        WorkMaterial::Aluminium6061,
        end_mill(10.0, 3, 12.0),
        haas(),
        CutKind::SideCut,
    ))
    .unwrap();
    assert_eq!(r.stepdown, Some(12.0));
    assert_eq!(
        r.notes,
        vec!["The stepdown is held at the flute length, 12 mm.".to_string()]
    );
    // An Adaptive takes the whole flute, and says nothing.
    let r = calculate(&ask(
        WorkMaterial::Aluminium6061,
        end_mill(10.0, 3, 12.0),
        haas(),
        CutKind::Adaptive,
    ))
    .unwrap();
    assert_eq!(r.stepdown, Some(12.0));
    assert!(r.notes.is_empty(), "{:?}", r.notes);
    // Long flutes: at most 3 x D.
    let r = calculate(&ask(
        WorkMaterial::Aluminium6061,
        end_mill(10.0, 3, 45.0),
        haas(),
        CutKind::Adaptive,
    ))
    .unwrap();
    assert_eq!(r.stepdown, Some(30.0));
    let mut own = ask(
        WorkMaterial::Aluminium6061,
        end_mill(10.0, 3, 12.0),
        haas(),
        CutKind::Adaptive,
    );
    own.stepdown = Some(15.0);
    assert_eq!(
        calculate(&own).unwrap_err(),
        "The stepdown 15 mm is deeper than the tool's 12 mm flutes."
    );
}

#[test]
fn tough_materials_take_less_stepover_and_finishing_feeds_slower() {
    let tool = end_mill(10.0, 4, 30.0);
    let mild = calculate(&ask(
        WorkMaterial::Steel1040,
        tool,
        haas(),
        CutKind::SideCut,
    ))
    .unwrap();
    let tough = calculate(&ask(
        WorkMaterial::Stainless316,
        tool,
        haas(),
        CutKind::SideCut,
    ))
    .unwrap();
    assert_eq!(mild.stepover, Some(2.0));
    assert_eq!(tough.stepover, Some(1.4));
    let finish = calculate(&ask(WorkMaterial::Steel1040, tool, haas(), CutKind::Finish)).unwrap();
    assert_eq!(finish.stepdown, None);
    assert_eq!(finish.stepover, None);
    assert_eq!(finish.feed, (0.05_f64 * 0.7 * 4.0 * 4_770.0).floor());
}

#[test]
fn what_is_not_given_is_said() {
    let mut tool = end_mill(10.0, 4, 30.0);
    tool.material = None;
    let machine = CalcMachine {
        rigidity: None,
        ..haas()
    };
    let r = calculate(&ask(WorkMaterial::Steel1040, tool, machine, CutKind::Slot)).unwrap();
    assert_eq!(
        r.notes,
        vec![
            "The tool's material is not given: worked out as carbide.".to_string(),
            "The machine's rigidity is not given: cuts sized for a small machine.".to_string(),
        ]
    );
    assert_eq!(r.stepdown, Some(4.0));
    let mut hss = end_mill(10.0, 4, 30.0);
    hss.material = Some(CutterMaterial::Hss);
    let r = calculate(&ask(WorkMaterial::Steel1040, hss, haas(), CutKind::Slot)).unwrap();
    // 25,000 / (pi x 10) = 795.8: 790 rpm.
    assert_eq!(r.spindle_rpm, 790.0);
    hss.material = Some(CutterMaterial::Cobalt);
    let r = calculate(&ask(WorkMaterial::Steel1040, hss, haas(), CutKind::Slot)).unwrap();
    assert_eq!(r.spindle_rpm, 910.0);
}

#[test]
fn refusals_in_words() {
    let m = haas();
    let e = |tool: CalcTool, cut: CutKind| {
        calculate(&ask(WorkMaterial::Steel1040, tool, m, cut)).unwrap_err()
    };
    assert_eq!(
        e(end_mill(0.0, 4, 20.0), CutKind::Slot),
        "The tool's diameter must be more than zero."
    );
    assert_eq!(
        e(end_mill(10.0, 0, 20.0), CutKind::Slot),
        "The tool's number of flutes must be given."
    );
    assert_eq!(
        e(end_mill(10.0, 4, 20.0), CutKind::Hole),
        "Only drills, taps and reamers are calculated for a hole."
    );
    let drill = CalcTool {
        kind: CalcToolKind::Drill,
        ..end_mill(10.0, 2, 40.0)
    };
    assert_eq!(
        e(drill, CutKind::Slot),
        "A drill, a tap or a reamer makes holes: calculate it for a hole."
    );
    let tap = CalcTool {
        kind: CalcToolKind::Tap { pitch: 0.0 },
        ..end_mill(8.0, 3, 15.0)
    };
    assert_eq!(
        e(tap, CutKind::Hole),
        "The tap's pitch must be more than zero."
    );
    let stopped = CalcMachine { max_rpm: 0.0, ..m };
    assert_eq!(
        calculate(&ask(
            WorkMaterial::Steel1040,
            end_mill(10.0, 4, 20.0),
            stopped,
            CutKind::Slot
        ))
        .unwrap_err(),
        "The machine's top spindle speed must be more than zero."
    );
}

// Calculator C1 + C1b: the shop's own numbers and the coolant.

fn carbide_end_mill_10() -> CalcTool {
    CalcTool {
        kind: CalcToolKind::EndMill,
        diameter: 10.0,
        flutes: 4,
        flute_length: 25.0,
        material: Some(CutterMaterial::Carbide),
    }
}

fn big_mill() -> CalcMachine {
    CalcMachine {
        min_rpm: 100.0,
        max_rpm: 30_000.0,
        max_feed: 20_000.0,
        power_kw: None,
        rigidity: Some(Rigidity::Medium),
    }
}

#[test]
fn flood_without_shop_numbers_gives_the_table_and_no_shop_mark() {
    let r = calculate(&ask(
        WorkMaterial::Steel1040,
        carbide_end_mill_10(),
        big_mill(),
        CutKind::Slot,
    ))
    .unwrap();
    let vc = WorkMaterial::Steel1040.row().carbide.vc;
    assert!(near(r.vc, vc, 0.5 * vc / 100.0 + 1.0), "{r:?}");
    assert!(!r.shop);
    assert!(
        r.notes.iter().all(|n| !n.contains("coolant")),
        "{:?}",
        r.notes
    );
    assert!(
        serde_json::to_value(&r).unwrap().get("shop").is_none(),
        "no shop key while unused"
    );
}

#[test]
fn shop_numbers_replace_the_tables_and_say_so() {
    let mut q = ask(
        WorkMaterial::Steel1040,
        carbide_end_mill_10(),
        big_mill(),
        CutKind::Slot,
    );
    let flood = calculate(&q).unwrap();
    q.shop = Some(ShopNumbers {
        carbide_vc: Some(100.0),
        ..ShopNumbers::default()
    });
    let shop = calculate(&q).unwrap();
    assert!(shop.shop);
    assert!(near(shop.vc, 100.0, 1.0), "{shop:?}");
    assert!(shop.spindle_rpm < flood.spindle_rpm);
    // Numbers for another tool material do not count.
    q.shop = Some(ShopNumbers {
        hss_vc: Some(10.0),
        ..ShopNumbers::default()
    });
    let other = calculate(&q).unwrap();
    assert!(!other.shop);
    assert_eq!(other.spindle_rpm, flood.spindle_rpm);
}

#[test]
fn shop_drill_numbers_replace_speed_and_feed_per_rev() {
    let drill = CalcTool {
        kind: CalcToolKind::Drill,
        diameter: 10.0,
        flutes: 2,
        flute_length: 50.0,
        material: Some(CutterMaterial::Hss),
    };
    let mut q = ask(WorkMaterial::Steel1040, drill, big_mill(), CutKind::Hole);
    q.shop = Some(ShopNumbers {
        hss_drill_vc: Some(20.0),
        hss_drill_f10: Some(0.2),
        ..ShopNumbers::default()
    });
    let r = calculate(&q).unwrap();
    assert!(r.shop);
    assert!(near(r.vc, 20.0, 0.5), "{r:?}");
    assert!(near(r.chip_load, 0.2, 1e-3), "{r:?}");
    // A tap uses its own number only.
    let tap = CalcTool {
        kind: CalcToolKind::Tap { pitch: 1.0 },
        diameter: 6.0,
        flutes: 3,
        flute_length: 20.0,
        material: Some(CutterMaterial::Hss),
    };
    let mut t = ask(WorkMaterial::Steel1040, tap, big_mill(), CutKind::Hole);
    t.shop = q.shop;
    assert!(!calculate(&t).unwrap().shop);
}

#[test]
fn mist_and_no_coolant_slow_steel_only() {
    let mut q = ask(
        WorkMaterial::Steel4140,
        carbide_end_mill_10(),
        big_mill(),
        CutKind::SideCut,
    );
    let flood = calculate(&q).unwrap();
    q.coolant = Coolant::Mist;
    let mist = calculate(&q).unwrap();
    assert!(near(mist.vc, flood.vc * 0.9, 1.5), "{mist:?} vs {flood:?}");
    assert!(mist.notes.iter().any(|n| n.contains("Mist coolant")));
    q.coolant = Coolant::Off;
    let dry = calculate(&q).unwrap();
    assert!(near(dry.vc, flood.vc * 0.8, 1.5), "{dry:?}");
    assert!(dry.notes.iter().any(|n| n.contains("No coolant")));
    q.coolant = Coolant::Air;
    assert!(
        calculate(&q)
            .unwrap()
            .notes
            .iter()
            .any(|n| n.contains("Air blast"))
    );
    // Aluminium: the same with or without coolant.
    let mut al = ask(
        WorkMaterial::Aluminium6061,
        carbide_end_mill_10(),
        big_mill(),
        CutKind::SideCut,
    );
    let al_flood = calculate(&al).unwrap();
    al.coolant = Coolant::Off;
    assert_eq!(calculate(&al).unwrap(), al_flood);
    // Holes too.
    let drill = CalcTool {
        kind: CalcToolKind::Drill,
        diameter: 8.0,
        flutes: 2,
        flute_length: 50.0,
        material: Some(CutterMaterial::Carbide),
    };
    let mut h = ask(WorkMaterial::Stainless304, drill, big_mill(), CutKind::Hole);
    let h_flood = calculate(&h).unwrap();
    h.coolant = Coolant::Mist;
    let h_mist = calculate(&h).unwrap();
    assert!(near(h_mist.vc, h_flood.vc * 0.9, 1.5), "{h_mist:?}");
}

/// mitcad#7215: titanium and gray cast iron milled: their speeds and chips,
/// titanium's stepover at 70 %, cast iron's whole, and the machine's caps
/// said as for the others.
#[test]
fn titanium_and_cast_iron_mill_by_their_rows() {
    let tool = end_mill(10.0, 4, 30.0);
    let titanium = WorkMaterial::Titanium6Al4V;
    let iron = WorkMaterial::CastIronGray;
    // 40,000 / (pi x 10) = 1,273 rpm; 0.035 x 4 x 1,270 = 177.8 mm/min.
    let slot = calculate(&ask(titanium, tool, haas(), CutKind::Slot)).unwrap();
    assert_eq!((slot.spindle_rpm, slot.feed), (1_270.0, 177.0));
    assert_eq!(slot.plunge_feed, 53.0);
    // 120,000 / (pi x 10) = 3,819 rpm; 0.05 x 4 x 3,810 = 762 mm/min.
    let slot = calculate(&ask(iron, tool, haas(), CutKind::Slot)).unwrap();
    assert_eq!((slot.spindle_rpm, slot.feed), (3_810.0, 762.0));
    // Tough: 70 % of the stepover. Cast iron is not.
    let side = |m| calculate(&ask(m, tool, haas(), CutKind::SideCut)).unwrap();
    assert_eq!(side(titanium).stepover, Some(1.4));
    assert_eq!(side(iron).stepover, Some(2.0));
    // HSS: 8 and 20 m/min.
    let hss = CalcTool {
        material: Some(CutterMaterial::Hss),
        ..tool
    };
    let rpm = |m| {
        calculate(&ask(m, hss, haas(), CutKind::Slot))
            .unwrap()
            .spindle_rpm
    };
    assert_eq!(rpm(titanium), 250.0);
    assert_eq!(rpm(iron), 630.0);
    // A router cannot turn a large mill so slowly: said, not hidden.
    let wide = end_mill(12.0, 4, 30.0);
    let r = calculate(&ask(titanium, wide, router(), CutKind::Slot)).unwrap();
    assert_eq!(r.spindle_rpm, 6_000.0);
    assert!(
        r.notes[0].starts_with("6,000 rpm is the machine's slowest speed"),
        "{:?}",
        r.notes
    );
    // A small cast iron cutter meets the machine's top speed.
    let small = end_mill(3.0, 2, 9.0);
    let r = calculate(&ask(iron, small, haas(), CutKind::Slot)).unwrap();
    assert_eq!(r.spindle_rpm, 10_000.0);
    assert!(r.notes[0].starts_with("10,000 rpm is the machine's top speed"));
}

/// mitcad#7215: holes in titanium and gray cast iron: carbide and HSS
/// drills, pecks, taps, and the refusals.
#[test]
fn titanium_and_cast_iron_drill_and_tap_by_their_rows() {
    let drill = CalcTool {
        kind: CalcToolKind::Drill,
        diameter: 10.0,
        flutes: 2,
        flute_length: 40.0,
        material: Some(CutterMaterial::Carbide),
    };
    let hole = |m, t| calculate(&ask(m, t, haas(), CutKind::Hole));
    // Carbide at 70 % of the milling speed: 28 and 84 m/min.
    let r = hole(WorkMaterial::Titanium6Al4V, drill).unwrap();
    assert_eq!((r.spindle_rpm, r.feed), (890.0, 71.0));
    assert_eq!(r.stepdown, Some(5.0));
    let r = hole(WorkMaterial::CastIronGray, drill).unwrap();
    assert_eq!((r.spindle_rpm, r.feed), (2_670.0, 534.0));
    assert_eq!(r.stepdown, Some(10.0));
    let hss = CalcTool {
        material: Some(CutterMaterial::Hss),
        ..drill
    };
    let r = hole(WorkMaterial::Titanium6Al4V, hss).unwrap();
    assert_eq!((r.spindle_rpm, r.feed), (250.0, 15.0));
    let r = hole(WorkMaterial::CastIronGray, hss).unwrap();
    assert_eq!((r.spindle_rpm, r.feed), (630.0, 94.0));
    // An M8 tap: 3 and 8 m/min, the feed its pitch times the speed.
    let tap = CalcTool {
        kind: CalcToolKind::Tap { pitch: 1.25 },
        diameter: 8.0,
        flutes: 3,
        flute_length: 15.0,
        material: Some(CutterMaterial::Hss),
    };
    let r = hole(WorkMaterial::Titanium6Al4V, tap).unwrap();
    assert_eq!((r.spindle_rpm, r.feed), (110.0, 1.25 * 110.0));
    let r = hole(WorkMaterial::CastIronGray, tap).unwrap();
    assert_eq!((r.spindle_rpm, r.feed), (310.0, 1.25 * 310.0));
    // Refused where the machine cannot turn a tap that slowly.
    for m in [WorkMaterial::Titanium6Al4V, WorkMaterial::CastIronGray] {
        let e = calculate(&ask(m, tap, router(), CutKind::Hole)).unwrap_err();
        assert!(e.starts_with("This tap should run at "), "{e}");
        let e = calculate(&ask(m, drill, haas(), CutKind::Slot)).unwrap_err();
        assert!(e.starts_with("A drill, a tap or a reamer makes holes"));
    }
}
