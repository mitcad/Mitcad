// SPDX-License-Identifier: MIT
#include "ValueStep.hpp"

#include <algorithm>
#include <cmath>

#include <QCoreApplication>
#include <QRegularExpression>
#include <QRegularExpressionMatch>

#include "LengthUnits.hpp"

namespace mitcad {
namespace {

// A unit as the model's expressions spell it (core/expr/src/units.rs,
// UNIT_NAMES) and its size in mm or degrees.
struct UnitSize {
  const char* name; // UTF-8
  double size;
};

constexpr double kPi = 3.14159265358979323846;

const UnitSize kLengthUnits[] = {
    {"um", 0.001},    {"micron", 0.001}, {"µm", 0.001},  {"μm", 0.001},      {"mm", 1.0},
    {"cm", 10.0},     {"m", 1000.0},     {"km", 1.0e6},  {"in", 25.4},       {"inch", 25.4},
    {"ft", 304.8},    {"foot", 304.8},   {"yd", 914.4},  {"mi", 1609344.0},  {"mil", 0.0254},
};

const UnitSize kAngleUnits[] = {
    {"deg", 1.0},
    {"°", 1.0},
    {"rad", 180.0 / kPi},
    {"grad", 0.9},
};

// The size of the unit a value of the kind shows, in mm or degrees; none
// for a unit of another kind (or any unit after a plain number).
std::optional<double> unitSize(ParameterKind kind, const QString& unit, double bareUnit) {
  if (kind == ParameterKind::Text) {
    return std::nullopt;
  }
  if (unit.isEmpty()) {
    // A bare length is in the design's unit, a bare angle in degrees.
    return kind == ParameterKind::Length && bareUnit > 0.0 && std::isfinite(bareUnit) ? bareUnit : 1.0;
  }
  if (kind == ParameterKind::Length) {
    for (const UnitSize& known : kLengthUnits) {
      if (unit == QString::fromUtf8(known.name)) {
        return known.size;
      }
    }
  } else if (kind == ParameterKind::Angle) {
    for (const UnitSize& known : kAngleUnits) {
      if (unit == QString::fromUtf8(known.name)) {
        return known.size;
      }
    }
  }
  return std::nullopt;
}

// Degrees as a hint shows them: "45°", "22.5°".
QString degreesText(double degrees) { return plainDecimal(degrees, 2) + QStringLiteral("°"); }

// Whether the hints say the value's own steps, which are an angle's.
bool ownSteps(const ValueStepLimit& limit) { return limit.step > 0.0; }

// The decimals a step needs: 0 for 1 and 10, 1 for 0.1.
int decimalsOf(double step) {
  double size = std::abs(step);
  int decimals = 0;
  while (decimals < 6 && std::abs(size - std::round(size)) > 1e-9 * std::max(1.0, size)) {
    size *= 10.0;
    ++decimals;
  }
  return decimals;
}

// A plain value's parts as the text has them, where its number starts and
// the size of its unit in mm or degrees.
struct PlainValue {
  QString naming; // `name = `, the field's own parameter (mitcad#231)
  QString number;
  QString space; // between the number and the unit
  QString unit;
  int start = 0;
  double size = 1.0;
};

// An optional `name = `, a number with an optional sign and a decimal point
// or comma, and at most one word after it, which must be a unit of the
// kind: no operator, no parameter, no exponent.
std::optional<PlainValue> plainValue(const QString& text, ParameterKind kind, double bareUnit) {
  static const QRegularExpression plain(
      QStringLiteral(R"(^\s*((?:[^\W\d]\w*\s*=(?!=)\s*)?)([-+]?(?:\d+(?:[.,]\d*)?|[.,]\d+))(\s*)([^\s\d.,+\-*/^()=;<>!%"']*)\s*$)"),
      QRegularExpression::UseUnicodePropertiesOption);
  const QRegularExpressionMatch match = plain.match(text);
  if (!match.hasMatch()) {
    return std::nullopt;
  }
  PlainValue value;
  value.naming = match.captured(1);
  value.number = match.captured(2);
  value.space = match.captured(3);
  value.unit = match.captured(4);
  value.start = static_cast<int>(match.capturedStart(2));
  const std::optional<double> size = unitSize(kind, value.unit, bareUnit);
  if (!size) {
    return std::nullopt;
  }
  value.size = *size;
  return value;
}

// The percent sign at the end of a ratio's text, with the blanks around it.
QRegularExpressionMatch percentSign(const QString& text) {
  static const QRegularExpression percent(QStringLiteral(R"(\s*%\s*$)"));
  return percent.match(text);
}

} // namespace

double valueStepFactor(Qt::KeyboardModifiers modifiers, bool macKeys) {
  const Qt::KeyboardModifiers held = modifiers & ~Qt::KeyboardModifiers(Qt::KeypadModifier);
  const Qt::KeyboardModifier fine = macKeys ? Qt::AltModifier : Qt::ControlModifier;
  if (held == Qt::NoModifier) {
    return 1.0;
  }
  if (held == Qt::ShiftModifier) {
    return 10.0;
  }
  if (held == fine) {
    return 0.1;
  }
  return 0.0;
}

QString valueStepHint(bool macKeys, const ValueStepLimit& limit) {
  if (ownSteps(limit)) {
    const double fine = limit.fine > 0.0 ? limit.fine : limit.step;
    if (std::abs(fine - limit.step) < 1e-9) {
      return QCoreApplication::translate("ValueStep", "Up/Down steps by %1").arg(degreesText(limit.step));
    }
    return (macKeys ? QCoreApplication::translate("ValueStep", "Up/Down steps by %1; Option by %2")
                    : QCoreApplication::translate("ValueStep", "Up/Down steps by %1; Ctrl by %2"))
        .arg(degreesText(limit.step), degreesText(fine));
  }
  return macKeys ? QCoreApplication::translate("ValueStep", "Up/Down steps the value; Shift ×10, Option ×0.1")
                 : QCoreApplication::translate("ValueStep", "Up/Down steps the value; Shift ×10, Ctrl ×0.1");
}

std::optional<QString> steppedValue(const QString& text, ParameterKind kind, double step,
                                    const ValueStepLimit& limit, double bareUnit) {
  if (kind == ParameterKind::Ratio) {
    // A step is 1 %: of "12 %" the number before the sign, of the fraction
    // 0.12 a hundredth (mitcad#6184).
    const QRegularExpressionMatch sign = percentSign(text);
    const double hundredth = sign.hasMatch() ? 1.0 : 0.01;
    ValueStepLimit shown = limit;
    shown.minimum = limit.minimum * 100.0 * hundredth;
    const std::optional<QString> next =
        steppedValue(text.left(sign.hasMatch() ? sign.capturedStart() : text.size()), ParameterKind::Unitless,
                     step * hundredth, shown);
    if (!next || !sign.hasMatch()) {
      return next;
    }
    return *next + QStringLiteral(" %");
  }
  if (kind == ParameterKind::Text || !std::isfinite(step) || step == 0.0) {
    return std::nullopt;
  }
  const std::optional<PlainValue> plain = plainValue(text, kind, bareUnit);
  if (!plain) {
    return std::nullopt;
  }
  QString number = plain->number;
  number.replace(QLatin1Char(','), QLatin1Char('.'));
  bool ok = false;
  const double value = number.toDouble(&ok); // the C locale: points only
  if (!ok || !std::isfinite(value)) {
    return std::nullopt;
  }
  if (ownSteps(limit)) {
    // To the next multiple of the value's own step, or of its fine one.
    const double by = (std::abs(step) < 1.0 && limit.fine > 0.0 ? limit.fine : limit.step) / plain->size;
    const double at = value / by;
    double next = (step > 0.0 ? std::floor(at + 1e-6) + 1.0 : std::ceil(at - 1e-6) - 1.0) * by;
    if (std::isfinite(limit.minimum) && next < limit.minimum / plain->size) {
      next = std::min(value, limit.minimum / plain->size);
    }
    return QString(plain->naming + plainDecimal(next, 6) + (plain->unit.isEmpty() ? QString() : plain->space) +
                   plain->unit);
  }
  const qsizetype point = number.indexOf(QLatin1Char('.'));
  const int written = point < 0 ? 0 : static_cast<int>(number.size() - point - 1);
  int decimals = std::max(written, decimalsOf(step));
  double next = value + step;
  if (std::isfinite(limit.minimum) && step < 0.0) {
    // The minimum in the unit shown (1 for a count, 0 for a length).
    const double least = limit.minimum / plain->size;
    const double slack = 1e-9 * std::max(1.0, std::abs(least));
    if (limit.above ? next <= least + slack : next < least - slack) {
      if (limit.above || value <= least + slack) {
        return text; // stopped: at or below its minimum already
      }
      next = least;
      decimals = std::max(decimals, 6);
    }
  }
  // Without a unit the space is only trailing blank, which is dropped.
  return QString(plain->naming + plainDecimal(next, decimals) + (plain->unit.isEmpty() ? QString() : plain->space) +
                 plain->unit);
}

std::optional<PlainValueRange> plainValueRange(const QString& text, ParameterKind kind) {
  QString value = text;
  if (kind == ParameterKind::Ratio) {
    // "12 %" or the fraction 0.12 (mitcad#6184), as steppedValue reads it.
    if (const QRegularExpressionMatch sign = percentSign(text); sign.hasMatch()) {
      value.truncate(sign.capturedStart());
    }
    kind = ParameterKind::Unitless;
  }
  const std::optional<PlainValue> plain = plainValue(value, kind, 1.0);
  if (!plain) {
    return std::nullopt;
  }
  // The unit or the percent sign is the last thing in the text.
  int end = static_cast<int>(text.size());
  while (end > plain->start && text.at(end - 1).isSpace()) {
    --end;
  }
  return PlainValueRange{plain->start, end - plain->start};
}

ValueStepLimit sketchDimensionStepLimit(const QString& type, bool signedOffset) {
  ValueStepLimit limit;
  if (signedOffset || type == QLatin1String("angle") || type == QLatin1String("arc_angle") ||
      type == QLatin1String("handle_angle") || type == QLatin1String("segment_angle")) {
    // ValueRange::Signed; an angle (an arc's sweep, a spline handle's, a
    // control polygon segment's too, mitcad#4706) is left as typed.
    return limit;
  }
  static const char* const kNotNegative[] = {"horizontal_distance",    "vertical_distance",
                                             "point_line_distance",    "line_distance",
                                             "tangent_distance",       "concentric_distance",
                                             "tangent_circle_distance", "tangent_point_distance"};
  limit.minimum = 0.0;
  limit.above = true; // ValueRange::Positive
  for (const char* name : kNotNegative) {
    if (type == QLatin1String(name)) {
      limit.above = false; // ValueRange::NotNegative
    }
  }
  return limit;
}

bool valueSteppable(const QString& text, ParameterKind kind) { return steppedValue(text, kind, 1.0).has_value(); }

QString valueStepButtonHint(bool macKeys, const ValueStepLimit& limit) {
  if (ownSteps(limit)) {
    const double fine = limit.fine > 0.0 ? limit.fine : limit.step;
    if (std::abs(fine - limit.step) < 1e-9) {
      return QCoreApplication::translate("ValueStep", "Steps by %1; hold to repeat").arg(degreesText(limit.step));
    }
    return (macKeys ? QCoreApplication::translate("ValueStep", "Steps by %1; Option by %2; hold to repeat")
                    : QCoreApplication::translate("ValueStep", "Steps by %1; Ctrl by %2; hold to repeat"))
        .arg(degreesText(limit.step), degreesText(fine));
  }
  return macKeys
             ? QCoreApplication::translate("ValueStep", "Steps the value; Shift ×10, Option ×0.1; hold to repeat")
             : QCoreApplication::translate("ValueStep", "Steps the value; Shift ×10, Ctrl ×0.1; hold to repeat");
}

} // namespace mitcad
