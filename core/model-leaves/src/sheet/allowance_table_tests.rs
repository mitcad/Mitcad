// SPDX-License-Identifier: MIT
//! Bend tables and unfold equations (mitcad#3122): a row's own value, the
//! linear values between rows, folds outside a table refused in words, the
//! CSV form, the shipped tables and the equation's checks.

use std::f64::consts::{FRAC_PI_2, PI};

use super::*;

fn row(thickness: f64, radius: f64, angle_deg: f64, value: f64) -> BendTableRow {
    BendTableRow {
        thickness,
        radius,
        angle_deg,
        value,
    }
}

/// A table of two thicknesses, two radii and two angles.
fn grid() -> Vec<BendTableRow> {
    vec![
        row(1.0, 1.0, 60.0, 1.6),
        row(1.0, 1.0, 120.0, 2.4),
        row(1.0, 3.0, 60.0, 3.6),
        row(1.0, 3.0, 120.0, 6.0),
        row(3.0, 1.0, 60.0, 2.4),
        row(3.0, 1.0, 120.0, 3.2),
        row(3.0, 3.0, 60.0, 4.4),
        row(3.0, 3.0, 120.0, 8.0),
    ]
}

#[test]
fn a_row_matching_the_fold_gives_its_value_exactly() {
    let rows = grid();
    for r in &rows {
        assert_eq!(
            table_value(&rows, r.thickness, r.radius, r.angle_deg).unwrap(),
            r.value
        );
    }
    // A fold of 120 degrees in radians, as the fold engine gives it.
    let a = table_allowance(
        BendTableValues::Allowance,
        &rows,
        3.0,
        3.0,
        -(120.0_f64.to_radians()),
    )
    .unwrap();
    assert_eq!(a, 8.0);
}

#[test]
fn between_rows_the_value_is_linear_in_each_key() {
    let rows = grid();
    // The angle: halfway between 60 and 120.
    assert!((table_value(&rows, 1.0, 1.0, 90.0).unwrap() - 2.0).abs() < 1e-12);
    // The radius: a quarter of the way from 1 to 3.
    assert!((table_value(&rows, 1.0, 1.5, 60.0).unwrap() - 2.1).abs() < 1e-12);
    // The thickness: halfway from 1 to 3.
    assert!((table_value(&rows, 2.0, 1.0, 60.0).unwrap() - 2.0).abs() < 1e-12);
    // All three: the thickness slices at radius 2 and 90 degrees are 3.4
    // (1 mm: 2.0 and 4.8) and 4.5 (3 mm: 2.8 and 6.2); halfway 3.95.
    assert!((table_value(&rows, 2.0, 2.0, 90.0).unwrap() - 3.95).abs() < 1e-12);
}

#[test]
fn a_fold_outside_the_table_is_refused_in_words() {
    let rows = grid();
    let error = table_value(&rows, 4.0, 1.0, 90.0).unwrap_err();
    assert_eq!(
        error,
        "the bend table does not reach a fold of 4 mm sheet with an inside radius of 1 mm bent \
         90°: its thicknesses run from 1 to 3 mm"
    );
    let error = table_value(&rows, 1.0, 0.5, 90.0).unwrap_err();
    assert!(
        error.ends_with("its inside radii for 1 mm sheet run from 1 to 3 mm"),
        "{error}"
    );
    let error = table_value(&rows, 3.0, 3.0, 150.0).unwrap_err();
    assert!(
        error.ends_with(
            "its angles for 3 mm sheet with an inside radius of 3 mm run from 60° to 120°"
        ),
        "{error}"
    );
    // A thickness between two that one of them does not reach in radius.
    let mut uneven = grid();
    uneven.retain(|r| !(r.thickness == 3.0 && r.radius == 1.0));
    let error = table_value(&uneven, 2.0, 1.0, 90.0).unwrap_err();
    assert!(
        error.ends_with("its inside radii for 3 mm sheet run from 3 to 3 mm"),
        "{error}"
    );
}

#[test]
fn a_table_of_deductions_gives_the_allowance_by_the_setbacks() {
    let rows = vec![row(2.0, 0.5, 60.0, 1.0), row(2.0, 0.5, 90.0, 1.5)];
    let a = table_allowance(BendTableValues::Deduction, &rows, 2.0, 0.5, FRAC_PI_2).unwrap();
    assert!((a - 3.5).abs() < 1e-12, "{a}");
    let a = table_allowance(BendTableValues::Deduction, &rows, 2.0, 0.5, PI / 3.0).unwrap();
    assert!((a - (5.0 * (PI / 6.0).tan() - 1.0)).abs() < 1e-12, "{a}");
    // A deduction table of a half turn or more is refused.
    let half = vec![row(2.0, 0.5, 180.0, 1.0)];
    assert!(
        check_rows(BendTableValues::Deduction, &half)
            .unwrap_err()
            .contains("180°")
    );
}

#[test]
fn the_rows_are_checked() {
    assert_eq!(
        check_rows(BendTableValues::Allowance, &[]).unwrap_err(),
        "the bend table has no rows"
    );
    let twice = [row(1.0, 1.0, 90.0, 2.0), row(1.0, 1.0, 90.0, 2.1)];
    assert!(
        check_rows(BendTableValues::Allowance, &twice)
            .unwrap_err()
            .starts_with("two rows of the bend table give different values")
    );
    for bad in [
        row(0.0, 1.0, 90.0, 2.0),
        row(1.0, -1.0, 90.0, 2.0),
        row(1.0, 1.0, 0.0, 2.0),
        row(1.0, 1.0, 90.0, 0.0),
        row(1.0, f64::NAN, 90.0, 2.0),
    ] {
        assert!(
            check_rows(BendTableValues::Allowance, &[bad]).is_err(),
            "{bad:?}"
        );
    }
    // A deduction may be 0 or below.
    assert!(check_rows(BendTableValues::Deduction, &[row(1.0, 1.0, 90.0, -0.2)]).is_ok());
}

#[test]
fn the_csv_form_reads_back_what_it_writes() {
    let rows = grid();
    let csv = write_csv(BendTableValues::Allowance, &rows);
    assert!(csv.starts_with("thickness_mm,radius_mm,angle_deg,allowance_mm\r\n"));
    assert_eq!(read_csv(&csv).unwrap(), (BendTableValues::Allowance, rows));
    // Semicolons with decimal commas, other column order, comments.
    let text = "# measured on the brake\nAngle;Deduction (mm);Radius;Thickness\n90;1,5;0,5;2\n\n60;1;0,5;2\n";
    let (values, read) = read_csv(text).unwrap();
    assert_eq!(values, BendTableValues::Deduction);
    assert_eq!(
        read,
        vec![row(2.0, 0.5, 90.0, 1.5), row(2.0, 0.5, 60.0, 1.0)]
    );
    // A header without the columns, and a cell that is not a number.
    assert!(
        read_csv("t,r,a,v\n1,1,90,2\n")
            .unwrap_err()
            .contains("must name the columns")
    );
    assert!(
        read_csv("thickness,radius,angle,allowance,deduction\n")
            .unwrap_err()
            .contains("not both")
    );
    assert_eq!(
        read_csv("thickness,radius,angle,allowance\n1,1,90,2\n1,x,90,2\n").unwrap_err(),
        "line 3 of the bend table's CSV text has no radius"
    );
    assert!(read_csv("").unwrap_err().contains("empty"));
}

#[test]
fn the_shipped_tables_cover_their_thicknesses_and_radii() {
    for preset in &BEND_TABLE_PRESETS {
        let rows = preset.rows();
        assert!(
            check_rows(BendTableValues::Allowance, &rows).is_ok(),
            "{}",
            preset.id
        );
        assert!(std::ptr::eq(
            BendTablePreset::find(preset.id).unwrap(),
            preset
        ));
        // Every row's allowance is the arc of its neutral surface, which
        // lies within the material.
        for r in &rows {
            let neutral = r.value / r.angle_deg.to_radians();
            assert!(
                neutral >= r.radius - 1e-3 && neutral <= r.radius + r.thickness / 2.0 + 1e-2,
                "{} {r:?}",
                preset.id
            );
        }
    }
    // Steel, 2 mm, 0.5 mm: k = 0.65 + 0.5 lg(0.25), A = pi/2 (0.5 + k).
    let steel = BendTablePreset::find("steel").unwrap().rows();
    assert_eq!(table_value(&steel, 2.0, 0.5, 90.0).unwrap(), 1.334);
    assert!(BendTablePreset::find("brass").is_none());
    // The stored id keeps its spelling, the label is American (mitcad#7228).
    assert_eq!(
        BendTablePreset::find("aluminium").unwrap().label,
        "Aluminum"
    );
}

#[test]
fn an_equation_gives_a_length_of_thickness_radius_and_angle() {
    let a =
        equation_allowance("angle * (radius + 0.44 * thickness)", 2.0, 0.5, -FRAC_PI_2).unwrap();
    assert!((a - FRAC_PI_2 * 1.38).abs() < 1e-12, "{a}");
    // A plain number is in millimetres, a length as it is.
    assert_eq!(equation_allowance("3.5", 2.0, 0.5, FRAC_PI_2).unwrap(), 3.5);
    let a = equation_allowance(
        "2 * (radius + thickness) * tan(angle / 2) - 1.5 mm",
        2.0,
        0.5,
        FRAC_PI_2,
    )
    .unwrap();
    assert!((a - 3.5).abs() < 1e-12, "{a}");
}

#[test]
fn a_wrong_equation_is_refused_when_it_is_entered() {
    assert!(check_equation("angle * (radius + 0.44 * thickness)").is_ok());
    let unknown = check_equation("angle * (radius + 0.44 * thicknes)").unwrap_err();
    assert_eq!(
        unknown,
        "the unfold equation uses “thicknes”: it may use thickness, radius and angle only"
    );
    let unread = check_equation("angle * (radius +").unwrap_err();
    assert!(
        unread.starts_with("the unfold equation cannot be read: "),
        "{unread}"
    );
    assert!(!unread.contains("byte"), "{unread}");
    let area = check_equation("thickness * radius").unwrap_err();
    assert!(
        area.starts_with("the unfold equation must give a length"),
        "{area}"
    );
    assert!(check_equation("  ").unwrap_err().contains("empty"));
    let mixed = check_equation("radius + angle").unwrap_err();
    assert!(
        mixed.starts_with("the unfold equation cannot be worked out: "),
        "{mixed}"
    );
}
