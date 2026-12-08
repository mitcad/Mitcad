// SPDX-License-Identifier: MIT
#pragma once

// The texts of a sketch's numeric readouts (mitcad#3401): lengths with the
// decimal places the design keeps for the unit they are shown in (the
// model's `sketch_length_decimals`, set in the Units dialog with the
// design's unit), angles in degrees with the design's angle places (four
// unless chosen, mitcad#3618). Rounded after the conversion to the unit,
// with that many places ("12.0000"), or, with trailing zeros trimmed
// (mitcad#3618), rounded to that many and without the zeros after the
// last digit that is not one ("12.5", "25"); a value that rounds to zero
// never reads "-0.0000" or "-0". Only the texts: values, expressions and
// the solver keep every digit, and an editor accepted with its rounded
// text unchanged sends the exact value (`exactText`) or the expression it
// was opened for.
//
// Header only: the sketch's and the 3D sketch's sources and their unit
// tests (tests/sketch_length_decimals.cpp, tests/sketch_number_style.cpp)
// use it without a source of its own.

#include <QJsonObject>
#include <QLocale>
#include <QString>

#include <algorithm>

namespace mitcad::sketch {

// The places of a unit without a choice of its own and the most there are
// (the model's DEFAULT_SKETCH_LENGTH_DECIMALS and
// MAX_SKETCH_LENGTH_DECIMALS).
constexpr int kDefaultLengthDecimals = 4;
constexpr int kMaxLengthDecimals = 12;
// Numeric sketch angle readouts of a design that chose no places of its
// own (the model's DEFAULT_SKETCH_ANGLE_DECIMALS, mitcad#3618).
constexpr int kAngleDecimals = 4;
// The places of the log lines UI tests read that are not readouts (the
// sketch's origin, an equal spacing): fixed, whatever the setting.
constexpr int kLogDecimals = 2;

// How a readout shows a number (mitcad#3618): `places` decimal places (0
// to kMaxLengthDecimals), fixed ("12.50") or, with `trim`, at most that
// many without trailing zeros ("12.5", "25"). A plain number of places is
// fixed, as every readout was before.
struct NumberStyle {
  int places = kDefaultLengthDecimals;
  bool trim = false;

  constexpr NumberStyle() = default;
  // NOLINTNEXTLINE(google-explicit-constructor): a number of places is a style.
  constexpr NumberStyle(int decimals, bool trimZeros = false) : places(decimals), trim(trimZeros) {}

  bool operator==(const NumberStyle& other) const { return places == other.places && trim == other.trim; }
  bool operator!=(const NumberStyle& other) const { return !(*this == other); }
};

// A design's sketch readouts (mitcad#3401, mitcad#3618): lengths in its
// unit and angles in degrees.
struct SketchNumberStyles {
  NumberStyle length{kDefaultLengthDecimals};
  NumberStyle angle{kAngleDecimals};

  bool operator==(const SketchNumberStyles& other) const {
    return length == other.length && angle == other.angle;
  }
  bool operator!=(const SketchNumberStyles& other) const { return !(*this == other); }

  // The styles the model's `document` query's `units` answer gives
  // (`sketch_length_decimals`, `sketch_length_trim`,
  // `sketch_angle_decimals`, `sketch_angle_trim`); what it leaves out is as
  // before: four fixed places.
  static SketchNumberStyles fromUnits(const QJsonObject& units) {
    SketchNumberStyles styles;
    styles.length.places =
        std::clamp(units.value(QStringLiteral("sketch_length_decimals")).toInt(kDefaultLengthDecimals), 0,
                   kMaxLengthDecimals);
    styles.length.trim = units.value(QStringLiteral("sketch_length_trim")).toBool(false);
    styles.angle.places =
        std::clamp(units.value(QStringLiteral("sketch_angle_decimals")).toInt(kAngleDecimals), 0, kMaxLengthDecimals);
    styles.angle.trim = units.value(QStringLiteral("sketch_angle_trim")).toBool(false);
    return styles;
  }
};

// `value` rounded to `style.places` places (0 to kMaxLengthDecimals),
// with that many places, or without the trailing zeros with `style.trim`
// (and without the point when nothing is left after it); "-0.00" and "-0"
// are "0.00" and "0".
inline QString fixedText(double value, NumberStyle style) {
  const int places = std::clamp(style.places, 0, kMaxLengthDecimals);
  QString text = QString::number(value, 'f', places);
  if (style.trim && places > 0) {
    int end = static_cast<int>(text.size());
    while (end > 0 && text.at(end - 1) == QLatin1Char('0')) {
      --end;
    }
    if (end > 0 && text.at(end - 1) == QLatin1Char('.')) {
      --end;
    }
    text.truncate(end);
  }
  if (text.startsWith(QLatin1Char('-')) &&
      std::all_of(text.cbegin() + 1, text.cend(),
                  [](QChar c) { return c == QLatin1Char('0') || c == QLatin1Char('.'); })) {
    text.remove(0, 1);
  }
  return text;
}

// A length in millimetres shown in a unit of `mmPerUnit` millimetres.
inline QString lengthText(double mm, double mmPerUnit, NumberStyle style) {
  return fixedText(mm / (mmPerUnit > 0.0 ? mmPerUnit : 1.0), style);
}

// An angle in radians as a number of degrees, without the sign "°", with
// the design's angle places (four fixed unless it chose others).
inline QString angleNumberText(double radians, NumberStyle style = NumberStyle(kAngleDecimals)) {
  return fixedText(radians * 180.0 / 3.14159265358979323846, style);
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
