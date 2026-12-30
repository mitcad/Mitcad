// SPDX-License-Identifier: MIT
//! `.wdr`: a driver's values as `key=value` lines under a head in square
//! brackets, in SI units (Vas in m³, Sd in m², Mms in kg).

use super::{line_error, lines};
use crate::driver::{DriverValues, Quantity};
use crate::error::{AcousticsError, setup};

/// A driver as a `.wdr` file gives it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DriverFile {
    pub brand: String,
    pub model: String,
    pub comment: String,
    pub values: DriverValues,
    /// The other lines of the file that had a value, as they were.
    pub others: Vec<(String, String)>,
}

/// The keys of the values, with the range a real driver's lies in.
const KEYS: [(&str, Quantity, f64, f64); 17] = [
    ("Fs", Quantity::Fs, 1.0, 50_000.0),
    ("Qts", Quantity::Qts, 0.01, 50.0),
    ("Qes", Quantity::Qes, 0.01, 500.0),
    ("Qms", Quantity::Qms, 0.05, 500.0),
    ("Vas", Quantity::Vas, 1e-8, 10.0),
    ("Re", Quantity::Re, 0.05, 5_000.0),
    ("Le", Quantity::Le, 0.0, 1.0),
    ("BL", Quantity::Bl, 0.05, 500.0),
    ("Mms", Quantity::Mms, 1e-6, 10.0),
    ("Cms", Quantity::Cms, 1e-7, 1.0),
    ("Rms", Quantity::Rms, 1e-4, 1_000.0),
    ("Sd", Quantity::Sd, 1e-6, 2.0),
    ("Xmax", Quantity::Xmax, 1e-6, 0.2),
    ("SPL", Quantity::Sensitivity, 40.0, 130.0),
    ("Znom", Quantity::RatedImpedance, 0.1, 5_000.0),
    ("Pe", Quantity::Power, 1e-3, 100_000.0),
    ("Z", Quantity::RatedImpedance, 0.1, 5_000.0),
];

/// Reads a `.wdr` file. A value of 0 is one its writer did not know. A
/// value no driver has is refused with its line: most often it is in
/// another unit.
pub fn read_wdr(text: &str) -> Result<DriverFile, AcousticsError> {
    let mut file = DriverFile::default();
    let mut found = false;
    for (number, line) in lines(text) {
        if line.is_empty() || line.starts_with([';', '#', '[']) {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            return line_error(number, "this line has no value: it is not a driver's file");
        };
        let (key, value) = (key.trim(), value.trim().trim_matches('"'));
        if value.is_empty() {
            continue;
        }
        let known = KEYS
            .iter()
            .find(|(name, ..)| name.eq_ignore_ascii_case(key));
        if let Some((_, quantity, least, most)) = known {
            let Some(number_of) = decimal(value) else {
                return line_error(number, "this value is not a number");
            };
            if number_of == 0.0 {
                continue;
            }
            if !(*least..=*most).contains(&number_of) {
                return line_error(
                    number,
                    "no driver has such a value: the file must be in meters, kilograms and ohms",
                );
            }
            // `Znom` before the shorter key.
            if file.values.get(*quantity).is_none() {
                file.values.set(*quantity, Some(number_of));
            }
            found = true;
            continue;
        }
        match key.to_ascii_lowercase().as_str() {
            "brand" | "manufacturer" if file.brand.is_empty() => file.brand = value.to_owned(),
            "model" if file.model.is_empty() => file.model = value.to_owned(),
            "comment" if file.comment.is_empty() => file.comment = value.to_owned(),
            _ => file.others.push((key.to_owned(), value.to_owned())),
        }
    }
    if !found {
        return setup("the file has no driver values");
    }
    Ok(file)
}

/// A number with a point or a comma for its decimals.
fn decimal(text: &str) -> Option<f64> {
    let text = if text.contains('.') {
        text.to_owned()
    } else {
        text.replace(',', ".")
    };
    text.parse::<f64>().ok().filter(|value| value.is_finite())
}

/// Writes a `.wdr` file of the known values.
pub fn write_wdr(file: &DriverFile) -> String {
    let mut text = String::from("[Driver]\r\n");
    let mut put = |key: &str, value: &str| {
        // One line each, whatever the texts hold.
        let value = value.split_whitespace().collect::<Vec<_>>().join(" ");
        text.push_str(key);
        text.push('=');
        text.push_str(&value);
        text.push_str("\r\n");
    };
    put("Brand", &file.brand);
    put("Model", &file.model);
    put("Comment", &file.comment);
    for (key, quantity, ..) in &KEYS[..KEYS.len() - 1] {
        if let Some(value) = file.values.get(*quantity) {
            put(key, &value.to_string());
        }
    }
    text
}
