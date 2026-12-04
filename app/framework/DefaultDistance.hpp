// SPDX-License-Identifier: MIT
#pragma once

// Preferences › General › Default distance (mitcad#3245, GitHub
// mitcad/Mitcad#854; app/COMMANDS.md "Default distance"): one length that
// the distance fields of new command panels start with, in every design and
// every session. Kept per user in the application's settings as a length
// with its unit ("panels/defaultDistance" = "5 mm" or "0.25 in"; the
// Preferences group of Export Settings), so that it is the same length in a
// design in mm and one in inches. Nothing kept, 0, or what does not read as
// a positive length is Off: each command starts as it always did.
//
// A field takes it when its InputDef is marked so
// (InputDef::withDefaultDistance: an independently entered distance, such as
// Extrude's, Press Pull's, Chamfer's, Offset Face's and Offset Plane's).
// CommandSession::setDefaults reads it when a new feature's panel starts,
// ahead of the field's remembered value (framework/RememberedValues.hpp);
// editing a feature loads its own values and Repeat restores the last OK's
// as before. Plain Qt Core, so that the unit tests use it without a panel.

#include <optional>

#include <QString>

namespace mitcad {

// The largest default distance, in mm (100 m).
inline constexpr double kMaxDefaultDistanceMillimetres = 100000.0;

// A text read as a default distance, in mm: a plain length with a unit of
// the length table ("5 mm", "0.25 in") or a bare number in `bareUnit` ("5");
// 0 (Off) for zero. None for anything else: an expression, a negative
// value, more than the largest, a text that is no number.
std::optional<double> defaultDistanceFrom(const QString& text, const QString& bareUnit);

// The text kept for `value` given in `unit` ("5 mm", "0.25 in"), the
// number with as many decimals as keep it; empty for 0 or less (Off).
QString defaultDistanceText(double value, const QString& unit);

// The kept text, as saved; empty when none is.
QString savedDefaultDistanceText();

// The default distance in mm; none when it is Off (nothing kept, 0) or what
// is kept does not read as a default distance (defaultDistanceFrom, in mm).
std::optional<double> savedDefaultDistance();

// Saves `value` given in `unit` (defaultDistanceText); 0 or less removes it
// (Off). False when it was already so.
bool saveDefaultDistance(double value, const QString& unit);

// The text a new panel's distance field starts with in a design in
// `designUnit`: the default distance at the same length in that unit
// ("0.196850394 in" for 5 mm, framework/LengthUnits.hpp exactLengthText).
// Empty, so that the field keeps its own start, when there is none or it is
// below the smallest value the field takes (InputDef::stepMinimum, in mm,
// not at it with `aboveMinimum`).
QString defaultDistanceStart(const std::optional<double>& millimetres, const QString& designUnit,
                             double stepMinimum, bool aboveMinimum);

} // namespace mitcad
