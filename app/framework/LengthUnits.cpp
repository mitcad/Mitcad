// SPDX-License-Identifier: MIT
#include "LengthUnits.hpp"

#include <algorithm>
#include <cmath>
#include <iterator>
#include <vector>

#include <QChar>
#include <QRegularExpression>

namespace mitcad {
namespace {

struct UnitSize {
  const char* name;
  double millimetres;
};

const UnitSize kUnits[] = {{"mm", 1.0},   {"cm", 10.0},    {"m", 1000.0},     {"um", 0.001},
                           {"in", 25.4},  {"ft", 304.8},   {"mil", 0.0254},   {"yd", 914.4}};

bool knownUnit(const QString& unit) {
  return std::any_of(std::begin(kUnits), std::end(kUnits),
                     [&unit](const UnitSize& size) { return unit == QLatin1String(size.name); });
}

bool metric(const QString& unit) {
  return unit == QLatin1String("mm") || unit == QLatin1String("cm") || unit == QLatin1String("m") ||
         unit == QLatin1String("um");
}

// Values from 10^first to 10^last decades: `below` mantissas under 1 unit,
// `above` from 1 up.
std::vector<double> decades(int first, int last, const std::vector<double>& below, const std::vector<double>& above) {
  std::vector<double> values;
  for (int exponent = first; exponent <= last; ++exponent) {
    const double scale = std::pow(10.0, exponent);
    for (const double mantissa : exponent < 0 ? below : above) {
      values.push_back(mantissa * scale);
    }
  }
  return values;
}

// The usual sizes of an imperial unit, ascending.
const std::vector<double>& niceValues(const QString& unit) {
  static const std::vector<double> inches = {
      0.0001, 0.0002, 0.0005, 0.001, 0.002, 0.005, 0.01, 0.02, 0.025, 0.05, 0.1, 0.125, 0.2, 0.25,
      0.5,    0.75,   1,      1.25,  1.5,   2,     2.5,  3,    4,     5,    6,   8,     10,  12,
      16,     18,     20,     24,    30,    36,    40,   48,   60,    72,   96,  120,   144, 192, 240};
  static const std::vector<double> coarse = {1, 2, 2.5, 5};
  static const std::vector<double> fine = {1, 1.5, 2, 2.5, 3, 4, 5, 6, 8};
  static const std::vector<double> feet = decades(-4, 3, coarse, fine);
  static const std::vector<double> mils = decades(-1, 5, fine, fine);
  if (unit == QLatin1String("in")) {
    return inches;
  }
  if (unit == QLatin1String("mil")) {
    return mils;
  }
  return feet; // ft and yd
}

// Two significant digits.
double twoDigits(double value) {
  if (value <= 0.0) {
    return value;
  }
  const double scale = std::pow(10.0, std::floor(std::log10(value)) - 1.0);
  return std::round(value / scale) * scale;
}

// Decimals for a quantity of `power` (1 length, 2 area, 3 volume) in a
// unit: 3 for mm, one more per decade of the unit's size.
int decimalsFor(const QString& unit, int power) {
  const double steps = std::log10(lengthUnitSize(unit)) * power;
  return std::clamp(3 + static_cast<int>(std::lround(steps)), 0, 12);
}

QString unitName(const QString& unit) { return unit.isEmpty() ? QStringLiteral("mm") : unit; }

} // namespace

double lengthUnitSize(const QString& unit) {
  for (const UnitSize& size : kUnits) {
    if (unit == QLatin1String(size.name)) {
      return size.millimetres;
    }
  }
  return 1.0;
}

QString plainDecimal(double value, int decimals) {
  QString text = QString::number(value, 'f', decimals);
  while (text.contains(QLatin1Char('.')) && (text.endsWith(QLatin1Char('0')) || text.endsWith(QLatin1Char('.')))) {
    text.chop(1);
  }
  return text == QStringLiteral("-0") ? QStringLiteral("0") : text;
}

double niceLength(double millimetres, const QString& unit) {
  const double exact = millimetres / lengthUnitSize(unit);
  if (metric(unit) || !knownUnit(unit) || exact == 0.0 || !std::isfinite(exact)) {
    return exact;
  }
  const double size = std::abs(exact);
  const std::vector<double>& values = niceValues(unit);
  double nice = 0.0;
  if (size < values.front() * 0.5 || size > values.back() * 1.5) {
    nice = twoDigits(size);
  } else {
    // The nearest by ratio: the one of the two around it whose ratio to it
    // is the smaller.
    const auto above = std::lower_bound(values.begin(), values.end(), size);
    if (above == values.end()) {
      nice = values.back();
    } else if (above == values.begin()) {
      nice = values.front();
    } else {
      const double upper = *above;
      const double lower = *(above - 1);
      nice = upper / size < size / lower ? upper : lower;
    }
  }
  return exact < 0.0 ? -nice : nice;
}

QString defaultLengthText(const QString& text, const QString& unit) {
  if (unit == QLatin1String("mm") || !knownUnit(unit)) {
    return text;
  }
  static const QRegularExpression number(QStringLiteral(R"(^\s*([+-]?(?:\d+(?:\.\d*)?|\.\d+))\s*(mm)?\s*$)"));
  const QRegularExpressionMatch match = number.match(text);
  if (!match.hasMatch()) {
    return text;
  }
  bool ok = false;
  const double millimetres = match.captured(1).toDouble(&ok);
  if (!ok || (millimetres == 0.0 && match.captured(2).isEmpty())) {
    return text;
  }
  return plainDecimal(niceLength(millimetres, unit), 9) + QLatin1Char(' ') + unit;
}

QString exactLengthText(double millimetres, const QString& unit) {
  const QString name = knownUnit(unit) ? unit : QStringLiteral("mm");
  const double size = lengthUnitSize(name);
  const double value = millimetres / size;
  if (!std::isfinite(value)) {
    return QString::number(value) + QLatin1Char(' ') + name;
  }
  // The fewest decimals within 1e-8 mm: a length that came from another
  // unit's rounded text goes back to its own short one.
  constexpr int kMostDecimals = 12;
  for (int decimals = 0; decimals < kMostDecimals; ++decimals) {
    const double scale = std::pow(10.0, decimals);
    if (std::abs(std::round(value * scale) / scale - value) * size <= 1e-8) {
      return plainDecimal(value, decimals) + QLatin1Char(' ') + name;
    }
  }
  return plainDecimal(value, kMostDecimals) + QLatin1Char(' ') + name;
}

std::optional<double> plainLength(const QString& text, const QString& bareUnit, QString* written) {
  static const QRegularExpression plain(
      QStringLiteral(R"(^\s*([+-]?(?:\d+(?:\.\d*)?|\.\d+)(?:[eE][+-]?\d+)?)\s*([A-Za-z]+)?\s*$)"));
  const QRegularExpressionMatch match = plain.match(text);
  if (!match.hasMatch()) {
    return std::nullopt;
  }
  bool ok = false;
  const double number = match.captured(1).toDouble(&ok);
  const QString unit = match.captured(2);
  const QString in = unit.isEmpty() ? bareUnit : unit;
  if (!ok || !std::isfinite(number) || !knownUnit(in)) {
    return std::nullopt;
  }
  if (written != nullptr) {
    *written = unit;
  }
  return number * lengthUnitSize(in);
}

QString sameLengthText(const QString& text, const QString& unit) {
  if (unit == QLatin1String("mm") || !knownUnit(unit)) {
    return text;
  }
  QString written;
  const std::optional<double> millimetres = plainLength(text, QStringLiteral("mm"), &written);
  if (!millimetres || (!written.isEmpty() && written != QLatin1String("mm")) ||
      (*millimetres == 0.0 && written.isEmpty())) {
    return text;
  }
  return exactLengthText(*millimetres, unit);
}

QString lengthInUnit(double millimetres, const QString& unit) {
  return coordinateInUnit(millimetres, unit) + QLatin1Char(' ') + unitName(unit);
}

QString areaInUnit(double squareMillimetres, const QString& unit) {
  const double size = lengthUnitSize(unit);
  return plainDecimal(squareMillimetres / (size * size), decimalsFor(unit, 2)) + QLatin1Char(' ') + unitName(unit) +
         QChar(0x00B2);
}

QString volumeInUnit(double cubicMillimetres, const QString& unit) {
  const double size = lengthUnitSize(unit);
  return plainDecimal(cubicMillimetres / (size * size * size), decimalsFor(unit, 3)) + QLatin1Char(' ') +
         unitName(unit) + QChar(0x00B3);
}

QString turnInDegrees(double degrees) {
  return plainDecimal(degrees, std::abs(degrees) < 1.0 ? 2 : 1) + QChar(0x00B0);
}

QString coordinateInUnit(double millimetres, const QString& unit) {
  return plainDecimal(millimetres / lengthUnitSize(unit), decimalsFor(unit, 1));
}

UnitLengthField unitLengthField(double minimumMillimetres, double maximumMillimetres, const QString& unit) {
  const double size = lengthUnitSize(unit);
  UnitLengthField field;
  field.minimum = minimumMillimetres / size;
  field.maximum = maximumMillimetres / size;
  if (!(field.minimum > 0.0)) {
    return field;
  }
  // The decimals of the smallest value's first digit; a hair below an exact
  // power of ten (0.001 mm) is still that power.
  const int resolving = std::clamp(static_cast<int>(std::ceil(-std::log10(field.minimum) - 1e-9)), 0, 12);
  const double decades = std::log10(size);
  const bool decimal = std::abs(decades - std::round(decades)) < 1e-9;
  field.decimals = std::min(resolving + (decimal ? 0 : 1), 12);
  field.step = std::pow(10.0, -resolving);
  return field;
}

bool millimetreUnit(const QString& unit) { return lengthUnitSize(unit) == 1.0; }

QString readoutLength(double millimetres, const QString& unit, const QString& millimetreText) {
  return millimetreUnit(unit) ? millimetreText : lengthInUnit(millimetres, unit);
}

QString readoutArea(double squareMillimetres, const QString& unit, const QString& millimetreText) {
  return millimetreUnit(unit) ? millimetreText : areaInUnit(squareMillimetres, unit);
}

QString readoutCoordinate(double millimetres, const QString& unit, const QString& millimetreText) {
  return millimetreUnit(unit) ? millimetreText : coordinateInUnit(millimetres, unit);
}

double curvatureInUnit(double perMillimetre, int power, const QString& unit) {
  return perMillimetre * std::pow(lengthUnitSize(unit), power);
}

QString fieldNumberInUnit(double millimetres, const QString& unit) {
  return plainDecimal(millimetres / lengthUnitSize(unit), 4);
}

QString fieldLengthInUnit(double millimetres, const QString& unit) {
  return fieldNumberInUnit(millimetres, unit) + QLatin1Char(' ') + unitName(unit);
}

QString lengthToRead(double millimetres, const QString& unit) {
  return fieldNumberInUnit(millimetres, unit) + kNoBreakSpace + unitName(unit);
}

QString unitsJoined(QString text, const char* places) {
  for (const char* place = places; *place != '\0'; ++place) {
    const QString number = QLatin1Char('%') + QString(QLatin1Char(*place));
    text.replace(number + QLatin1Char(' '), number + kNoBreakSpace);
  }
  return text;
}

int decimalsInUnit(int millimetreDecimals, const QString& unit) {
  const int more = static_cast<int>(std::ceil(std::log10(lengthUnitSize(unit)) - 1e-9));
  return std::clamp(millimetreDecimals + more, 0, 12);
}

QString feedUnit(const QString& unit) { return unitName(unit) + QStringLiteral("/min"); }

QString feedPerTurnUnit(const QString& unit) { return unitName(unit) + QStringLiteral("/rev"); }

QString feedInUnit(double millimetresPerMinute, const QString& unit) {
  return fieldNumberInUnit(millimetresPerMinute, unit) + kNoBreakSpace + feedUnit(unit);
}

QString roundedFeedInUnit(double millimetresPerMinute, const QString& unit, const QLocale& locale) {
  const auto rounded = [](double value, int decimals) {
    const double scale = std::pow(10.0, decimals);
    return std::round(value * scale) / scale;
  };
  const double value = millimetresPerMinute / lengthUnitSize(unit);
  int decimals = decimalsInUnit(0, unit);
  const double shown = rounded(value, decimals);
  while (decimals > 0 && std::abs(rounded(shown, decimals - 1) - shown) < 1e-9) {
    --decimals;
  }
  return locale.toString(shown, 'f', decimals) + kNoBreakSpace + feedUnit(unit);
}

QString feedPerTurnInUnit(double millimetres, const QString& unit) {
  return QString::number(millimetres / lengthUnitSize(unit), 'g', 4) + kNoBreakSpace + feedPerTurnUnit(unit);
}

QString surfaceSpeedUnit(const QString& unit) {
  return knownUnit(unit) && !metric(unit) ? QStringLiteral("ft/min") : QStringLiteral("m/min");
}

QString surfaceSpeedInUnit(double metresPerMinute, const QString& unit, const QLocale& locale) {
  const QString label = surfaceSpeedUnit(unit);
  const bool feet = label == QLatin1String("ft/min");
  return locale.toString(feet ? metresPerMinute / 0.3048 : metresPerMinute, 'f', feet ? 0 : 1) + kNoBreakSpace + label;
}

QString fractionalLengthText(double millimetres, LengthDisplay display) {
  // Counted in 64ths of an inch, exactly up to 2^53.
  constexpr double kLargest = 9.0e15;
  const double steps = std::round(std::abs(millimetres) / 25.4 * kInchFractions);
  if (display == LengthDisplay::Decimal || !std::isfinite(steps) || steps > kLargest) {
    return QString();
  }
  long long count = static_cast<long long>(steps);
  const bool negative = millimetres < 0.0 && count > 0;
  long long feet = 0;
  if (display == LengthDisplay::FeetInches) {
    constexpr long long kFoot = 12LL * kInchFractions;
    feet = count / kFoot;
    count %= kFoot;
  }
  const long long whole = count / kInchFractions;
  long long numerator = count % kInchFractions;
  long long denominator = kInchFractions;
  while (numerator > 0 && numerator % 2 == 0) {
    numerator /= 2;
    denominator /= 2;
  }
  QString inches;
  if (numerator == 0) {
    inches = QString::number(whole);
  } else if (whole == 0) {
    inches = QStringLiteral("%1/%2").arg(numerator).arg(denominator);
  } else {
    inches = QStringLiteral("%1 %2/%3").arg(whole).arg(numerator).arg(denominator);
  }
  inches += QLatin1Char('"');
  const QString text = feet > 0 ? QStringLiteral("%1' %2").arg(feet).arg(inches) : inches;
  if (negative) {
    return QStringLiteral("-%1").arg(text);
  }
  return text;
}

namespace {

// The design's own text of a length, without the other unit.
QString designLength(double millimetres, const LengthFormat& format) {
  const QString fractional = fractionalLengthText(millimetres, format.display);
  return fractional.isEmpty() ? lengthInUnit(millimetres, format.unit) : fractional;
}

// A signed component in the design's unit alone (componentLengthInUnit).
QString designComponent(double millimetres, const LengthFormat& format, double kept);

// Beside the other unit, a decimal inch design's own inches have at least 3
// decimals as the other unit's inches do ("1.000 in (25.4 mm)"); more where
// the design shows more ("0.0315 in"). Any other text as it is.
QString paddedInches(const QString& shown, const LengthFormat& format) {
  if (format.display != LengthDisplay::Decimal || format.unit != QLatin1String("in") ||
      !shown.endsWith(QStringLiteral(" in"))) {
    return shown;
  }
  QString number = shown.left(shown.size() - 3);
  const qsizetype point = number.indexOf(QLatin1Char('.'));
  if (point < 0) {
    number += QLatin1Char('.');
  }
  const qsizetype decimals = point < 0 ? 0 : number.size() - point - 1;
  for (qsizetype i = decimals; i < 3; ++i) {
    number += QLatin1Char('0');
  }
  return number + QStringLiteral(" in");
}

} // namespace

QString lengthInUnit(double millimetres, const LengthFormat& format) {
  const QString shown = designLength(millimetres, format);
  return format.otherUnit
             ? withOtherUnit(paddedInches(shown, format), otherUnitLength(millimetres, format.unit))
             : shown;
}

QString areaInUnit(double squareMillimetres, const LengthFormat& format) {
  const QString shown = areaInUnit(squareMillimetres, format.unit);
  return format.otherUnit ? withOtherUnit(shown, otherUnitArea(squareMillimetres, format.unit)) : shown;
}

QString volumeInUnit(double cubicMillimetres, const LengthFormat& format) {
  const QString shown = volumeInUnit(cubicMillimetres, format.unit);
  return format.otherUnit ? withOtherUnit(shown, otherUnitVolume(cubicMillimetres, format.unit)) : shown;
}

QString coordinateInUnit(double millimetres, const LengthFormat& format) {
  return coordinateInUnit(millimetres, format.unit);
}

QString componentLengthInUnit(double millimetres, const LengthFormat& format, double kept) {
  const QString shown = designComponent(millimetres, format, kept);
  if (!format.otherUnit) {
    return shown;
  }
  // Below what is kept the component is zero in both units.
  const bool zero = !std::isfinite(millimetres) || std::abs(millimetres) < kept;
  return withOtherUnit(paddedInches(shown, format), otherUnitLength(zero ? 0.0 : millimetres, format.unit));
}

QString otherLengthUnit(const QString& unit) {
  return knownUnit(unit) && !metric(unit) ? QStringLiteral("mm") : QStringLiteral("in");
}

QString otherUnitLength(double millimetres, const QString& unit) {
  if (otherLengthUnit(unit) == QLatin1String("mm")) {
    return lengthInUnit(millimetres, QStringLiteral("mm"));
  }
  QString number = QString::number(millimetres / 25.4, 'f', 3);
  if (number == QStringLiteral("-0.000")) {
    number = QStringLiteral("0.000");
  }
  return number + QStringLiteral(" in");
}

QString otherUnitArea(double squareMillimetres, const QString& unit) {
  return areaInUnit(squareMillimetres, otherLengthUnit(unit));
}

QString otherUnitVolume(double cubicMillimetres, const QString& unit) {
  return volumeInUnit(cubicMillimetres, otherLengthUnit(unit));
}

QString withOtherUnit(const QString& shown, const QString& other) { return QStringLiteral("%1 (%2)").arg(shown, other); }

QString withoutOtherUnit(const QString& text) {
  static const QRegularExpression dual(
      QStringLiteral("^(.*\\S) \\(-?\\d+(?:\\.\\d+)? (?:in|mm)[\\x{00B2}\\x{00B3}]?\\)$"),
      QRegularExpression::DotMatchesEverythingOption);
  const QRegularExpressionMatch match = dual.match(text);
  return match.hasMatch() ? match.captured(1) : text;
}

namespace {

QString designComponent(double millimetres, const LengthFormat& format, double kept) {
  if (!std::isfinite(millimetres) || std::abs(millimetres) < kept) {
    // Below what is kept: zero, without a sign.
    return designLength(0.0, format);
  }
  const QString shown = designLength(millimetres, format);
  // Shown as zero: the fractional text's whole count of 64ths is 0, the
  // decimal one's number is 0.
  const bool fractional = format.display != LengthDisplay::Decimal;
  const QString unit = fractional ? QStringLiteral("in") : unitName(format.unit);
  const double size = lengthUnitSize(unit);
  const double value = millimetres / size;
  const int decimals = fractional ? 0 : decimalsFor(unit, 1);
  const bool zero = fractional ? std::round(std::abs(millimetres) / 25.4 * kInchFractions) == 0.0
                               : plainDecimal(value, decimals) == QStringLiteral("0");
  if (!zero) {
    return shown;
  }
  for (int more = std::max(decimals, 1); more <= 12; ++more) {
    const QString number = plainDecimal(value, more);
    if (number != QStringLiteral("0")) {
      return number + QLatin1Char(' ') + unit;
    }
  }
  return plainDecimal(value, 12) + QLatin1Char(' ') + unit;
}

} // namespace

} // namespace mitcad
