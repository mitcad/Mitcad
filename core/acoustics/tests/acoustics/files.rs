// SPDX-License-Identifier: MIT
//! The text files of loudspeaker building: their variants, and what is
//! refused with its line (A3, A4, E5).

use mitcad_acoustics::files::{read_frd, read_wdr, read_zma, write_frd, write_wdr, write_zma};
use mitcad_acoustics::{AcousticsError, Curve, Quantity};

/// The number of the line an error names.
fn line<T: std::fmt::Debug>(result: Result<T, AcousticsError>) -> usize {
    match result {
        Err(AcousticsError::Line { line, what }) => {
            assert!(!what.is_empty());
            line
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn curves_are_read_in_every_usual_form() {
    let wanted = Curve {
        frequencies: vec![20.0, 1_000.5, 20_000.0],
        values: vec![71.5, 88.0, 80.25],
        phases: vec![-10.0, 45.5, 170.0],
    };
    for text in [
        "20 71.5 -10\n1000.5 88 45.5\n20000 80.25 170\n",
        // Comments of every sort, tabs, the other line end, a byte order
        // mark.
        "\u{feff}* measured\r\n\"a name\"\r\n; more\r\n\r\n20\t71.5\t-10\r\n1000.5\t88\t45.5\r\n# end\r\n20000\t80.25\t170\r\n",
        // A head of titles, commas between the numbers, powers of ten.
        "Freq(Hz), SPL(dB), Phase(deg)\n20, 71.5, -10\n1.0005e3, 88.0, 45.5\n2E4,80.25,170\n",
        // Commas for the decimals.
        "20,0;71,5;-10\n1000,5;88;45,5\n20000;80,25;170\n",
        "20,0 71,5 -10,0\n1000,5 88,0 45,5\n20000,0 80,25 170,0",
        // More columns than three, and the 0 Hz of a transform.
        "0 0 0 1\n20 71.5 -10 0.9\n1000.5 88 45.5 0.9\n20000 80.25 170 1\n",
    ] {
        assert_eq!(read_frd(text), Ok(wanted.clone()), "{text:?}");
    }
    let without = read_frd("20 71.5\n1000 88\n").expect("a curve without phases");
    assert!(without.phases.is_empty());
    assert_eq!(without.at(20.0), Some((71.5, 0.0)));
    assert_eq!(without.at(19.0), None);
}

#[test]
fn a_curve_that_is_none_is_refused_with_its_line() {
    assert_eq!(line(read_frd("* a\n20 70 0\n30 x 0\n40 70 0")), 3);
    assert_eq!(line(read_frd("20 70 0\n40 70 0\n30 70 0")), 3);
    assert_eq!(line(read_frd("20 70 0\n40 70")), 2);
    assert_eq!(line(read_frd("20 70 0\n\n40")), 3);
    assert_eq!(line(read_frd("-20 70 0")), 1);
    assert_eq!(line(read_frd("20 7000 0")), 1);
    assert_eq!(line(read_frd("20 NaN 0")), 1);
    assert_eq!(line(read_zma("20 6 0\n30 -6 0")), 2);
    assert_eq!(line(read_zma("20 6 0\n30 0 0")), 2);
    for text in ["", "just a text\nof two lines", "20 70 0"] {
        assert!(matches!(read_frd(text), Err(AcousticsError::Setup(_))));
    }
}

#[test]
fn curves_are_written_and_read_again() {
    let curve = Curve {
        frequencies: vec![20.0, 200.0, 2_000.0],
        values: vec![6.5, 32.25, 7.125],
        phases: vec![30.0, -200.0, 720.5],
    };
    let text = write_zma(&curve, "a woofer\nin its box").expect("a text");
    let again = read_zma(&text).expect("the same");
    assert_eq!(again.frequencies, curve.frequencies);
    assert_eq!(again.values, curve.values);
    // Between −180° and 180°.
    assert_eq!(again.phases, [30.0, 160.0, 0.5]);
    assert!(read_frd(&write_frd(&curve, "").expect("a text")).is_ok());
    assert!(write_frd(&Curve::default(), "nothing").is_err());
}

#[test]
fn a_drivers_file_is_read_and_written() {
    let text = "[Driver]\r\nBrand=Own\r\nModel=\"W165\"\r\nfs=42.5\r\nQts=0,43\r\nQms=3.7\r\nQes=0\r\n\
                Vas=0.0292\r\nSd=0.0137\r\nRe=5.6\r\nLe=0.0004\r\nBL=6.2\r\nXmax=0.005\r\nZnom=8\r\nZ=9\r\n\
                Pe=50\r\nSPL=87.5\r\nDia=0.132\r\n";
    let file = read_wdr(text).expect("a driver");
    assert_eq!((file.brand.as_str(), file.model.as_str()), ("Own", "W165"));
    for (quantity, value) in [
        (Quantity::Fs, 42.5),
        (Quantity::Qts, 0.43),
        (Quantity::Vas, 0.0292),
        (Quantity::Bl, 6.2),
        (Quantity::RatedImpedance, 8.0),
        (Quantity::Power, 50.0),
        (Quantity::Sensitivity, 87.5),
    ] {
        assert_eq!(file.values.get(quantity), Some(value), "{quantity:?}");
    }
    // 0 is a value its writer did not know.
    assert_eq!(file.values.get(Quantity::Qes), None);
    assert_eq!(file.others, [("Dia".to_owned(), "0.132".to_owned())]);
    let again = read_wdr(&write_wdr(&file)).expect("the same");
    assert_eq!(again.values, file.values);
    assert_eq!(again.model, file.model);
}

#[test]
fn a_drivers_file_that_is_none_is_refused_with_its_line() {
    // An area in cm², a word for a number, a line without a value.
    assert_eq!(line(read_wdr("[Driver]\nFs=42\nSd=137")), 3);
    assert_eq!(line(read_wdr("[Driver]\nFs=low")), 2);
    assert_eq!(line(read_wdr("20 88 0\n30 88 0")), 1);
    assert!(matches!(
        read_wdr("[Driver]\nBrand=None"),
        Err(AcousticsError::Setup(_))
    ));
}
