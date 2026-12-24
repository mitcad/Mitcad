// SPDX-License-Identifier: MIT
//! Why a flight cannot be computed, in words.

use std::fmt;

#[derive(Clone, Debug, PartialEq)]
pub enum FlightError {
    /// The mass or the inertia is not one a body can have.
    Mass(String),
    /// The strips, sections or influence do not fit together.
    Air(String),
    /// A start, control or duration out of range.
    Input(String),
    /// No balanced flight was found: why, and what would help.
    NoTrim(String),
    /// The motion's roots were not found.
    Modes(String),
    /// The caller cancelled the flight.
    Cancelled,
}

impl fmt::Display for FlightError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FlightError::Mass(text)
            | FlightError::Air(text)
            | FlightError::Input(text)
            | FlightError::NoTrim(text)
            | FlightError::Modes(text) => f.write_str(text),
            FlightError::Cancelled => f.write_str("the flight was cancelled"),
        }
    }
}

impl std::error::Error for FlightError {}
