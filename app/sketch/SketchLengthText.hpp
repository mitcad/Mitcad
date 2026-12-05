// SPDX-License-Identifier: MIT
#pragma once

// The texts of a sketch's numeric readouts (mitcad#3401): lengths with the
// decimal places the design keeps for the unit they are shown in (the
// model's `sketch_length_decimals`, set in the Units dialog with the
// design's unit), angles in degrees with four places. Rounded after the
// conversion to the unit, always with that many places ("12.0000"), and a
// value that rounds to zero never reads "-0.0000". Only the texts: values,
// expressions and the solver keep every digit, and an editor accepted with
// its rounded text unchanged sends the exact value (`exactText`) or the
// expression it was opened for.
//
// Header only: the sketch's and the 3D sketch's sources and their unit
// tests (tests/sketch_length_text.cpp) use it without a source of its own.

#include <QLocale>
#include <QString>

#include <algorithm>

namespace mitcad::sketch {

// The places of a unit without a choice of its own and the most there are
// (the model's DEFAULT_SKETCH_LENGTH_DECIMALS and
// MAX_SKETCH_LENGTH_DECIMALS).
constexpr int kDefaultLengthDecimals = 4;
constexpr int kMaxLengthDecimals = 12;
// Numeric sketch angle readouts, whatever the lengths' places.
constexpr int kAngleDecimals = 4;
// The places of the log lines UI tests read that are not readouts (the
// sketch's origin, an equal spacing): fixed, whatever the setting.
constexpr int kLogDecimals = 2;

// `value` rounded to `decimals` places (0 to kMaxLengthDecimals), with
// that many places; "-0.00" is "0.00".
inline QString fixedText(double value, int decimals) {
  const int places = std::clamp(decimals, 0, kMaxLengthDecimals);
  QString text = QString::number(value, 'f', places);
  if (text.startsWith(QLatin1Char('-')) &&
      std::all_of(text.cbegin() + 1, text.cend(),
                  [](QChar c) { return c == QLatin1Char('0') || c == QLatin1Char('.'); })) {
    text.remove(0, 1);
  }
  return text;
}

// A length in millimetres shown in a unit of `mmPerUnit` millimetres.
inline QString lengthText(double mm, double mmPerUnit, int decimals) {
  return fixedText(mm / (mmPerUnit > 0.0 ? mmPerUnit : 1.0), decimals);
}

// An angle in radians as a number of degrees, without the sign "°".
inline QString angleNumberText(double radians) {
  return fixedText(radians * 180.0 / 3.14159265358979323846, kAngleDecimals);
}

// `value` exactly, as few digits as read back the same, never with an
// exponent: what an editor sends for its rounded text left unchanged.
inline QString exactText(double value) {
  if (value == 0.0) {
    return QStringLiteral("0");
  }
  return QString::number(value, 'f', QLocale::FloatingPointShortest);
}

} // namespace mitcad::sketch
