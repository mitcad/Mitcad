// SPDX-License-Identifier: MIT
#include "PaperUnits.hpp"

#include <algorithm>
#include <cmath>

#include <QChar>

#include "../framework/LengthUnits.hpp"
#include "../framework/Numbers.hpp"

namespace mitcad::drawings {
namespace {

// Whether `unit` is one of the length table's units.
bool lengthUnit(const QString& unit) {
  return unit == QLatin1String("mm") || lengthUnitSize(unit) != 1.0;
}

// The decimals that resolve 0.0001 mm in `unit` (as a tolerance field's,
// ToleranceUnit): 4 in a power of ten of the millimetre below it, one more
// for the others.
int decimalsOf(const QString& unit) {
  const double decades = std::log10(lengthUnitSize(unit));
  return std::clamp(4 + static_cast<int>(std::ceil(decades - 1e-9)), 0, 9);
}

} // namespace

QString paperUnit(const QString& paperUnits, const QString& sheetUnits, const QString& designUnit) {
  for (const QString& unit : {paperUnits, sheetUnits, designUnit}) {
    if (!unit.isEmpty()) {
      return lengthUnit(unit) ? unit : QStringLiteral("mm");
    }
  }
  return QStringLiteral("mm");
}

QString paperLengthText(double millimetres, const QString& unit) {
  if (!lengthUnit(unit) || unit == QLatin1String("mm")) {
    return QString::number(millimetres, 'g', 6);
  }
  return plainDecimal(millimetres / lengthUnitSize(unit), decimalsOf(unit));
}

QString paperLengthCaption(double millimetres, const QString& unit) {
  const QString shown = lengthUnit(unit) ? unit : QStringLiteral("mm");
  return paperLengthText(millimetres, shown) + QChar(0x00A0) + shown;
}

std::optional<double> paperLengthMillimetres(const QString& text, const QString& unit) {
  const QString in = lengthUnit(unit) ? unit : QStringLiteral("mm");
  std::optional<double> millimetres;
  if (const std::optional<double> bare = parsePlainNumber(text)) {
    millimetres = *bare * lengthUnitSize(in);
  } else {
    // A number with a unit written after it; a decimal comma as a point.
    QString pointed = text;
    pointed.replace(QLatin1Char(','), QLatin1Char('.'));
    millimetres = plainLength(pointed, in);
  }
  if (!millimetres || !std::isfinite(*millimetres)) {
    return std::nullopt;
  }
  if (in == QLatin1String("mm")) {
    return *millimetres + 0.0;
  }
  return std::round(*millimetres * 1e9) / 1e9 + 0.0;
}

double paperLengthWithin(double millimetres, double minimum, double maximum, const QString& unit) {
  const QString shown = paperLengthText(millimetres, unit);
  if (millimetres < minimum && shown == paperLengthText(minimum, unit)) {
    return minimum;
  }
  if (millimetres > maximum && shown == paperLengthText(maximum, unit)) {
    return maximum;
  }
  return millimetres;
}

QString paperMillimetreValue(double millimetres) {
  for (int digits = 6; digits < 17; ++digits) {
    const QString text = QString::number(millimetres, 'g', digits);
    if (text.toDouble() == millimetres) {
      return text;
    }
  }
  return QString::number(millimetres, 'g', 17);
}

std::optional<double> paperGridStep(const QString& text, const QList<QPair<QString, QString>>& choices,
                                    const QString& unit) {
  QString typed = text.trimmed();
  typed.replace(QChar(0x00A0), QLatin1Char(' '));
  // A choice by its caption: its own step, not the caption read back
  // (5 mm shows as 0.19685 in, which is 4.99999 mm).
  for (const auto& [value, caption] : choices) {
    QString shown = caption;
    shown.replace(QChar(0x00A0), QLatin1Char(' '));
    bool number = false;
    const double step = value.toDouble(&number);
    if (number && typed.compare(shown, Qt::CaseInsensitive) == 0 && step >= kPaperGridStepMin &&
        step <= kPaperGridStepMax) {
      return step;
    }
  }
  const std::optional<double> millimetres = paperLengthMillimetres(typed, unit);
  if (!millimetres) {
    return std::nullopt;
  }
  const double step = paperLengthWithin(*millimetres, kPaperGridStepMin, kPaperGridStepMax, unit);
  if (!(step >= kPaperGridStepMin && step <= kPaperGridStepMax)) {
    return std::nullopt;
  }
  return step;
}

QList<QPair<QString, QString>> titleBlockGridChoices(double own, const QString& off) {
  const QString mm = QStringLiteral("mm");
  QList<QPair<QString, QString>> choices{{QStringLiteral("0"), off}};
  for (const double step : {0.5, 1.0, 2.0, 2.5, 5.0, 10.0}) {
    choices.append({paperLengthText(step, mm), paperLengthCaption(step, mm)});
  }
  // A step typed before is shown as it is.
  const QString ownStep = paperLengthText(own, mm);
  if (std::none_of(choices.cbegin(), choices.cend(),
                   [&ownStep](const QPair<QString, QString>& choice) { return choice.first == ownStep; })) {
    choices.append({ownStep, paperLengthCaption(own, mm)});
  }
  return choices;
}

} // namespace mitcad::drawings
