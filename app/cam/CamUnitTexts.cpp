// SPDX-License-Identifier: MIT
#include "CamUnitTexts.hpp"

#include <algorithm>
#include <cmath>
#include <cstddef>

#include <QCoreApplication>
#include <QJsonArray>
#include <QJsonValue>

#include "../framework/LengthUnits.hpp"
#include "CamMessages.hpp"
#include "CamToolpaths.hpp"

namespace mitcad::cam {
namespace {

QString tr(const char* text) { return QCoreApplication::translate("mitcad::cam", text); }

// What an empty spacing leaves between the copies' stock (AUTO_GAP in
// core/model/src/cam/pattern.rs).
constexpr double kCopyGap = 10.0;

// A tool's or a depth's length: in mm with `digits` significant digits, as
// these texts always had it; in another unit as the fields show it.
QString sizeText(double millimetres, const QString& unit, int digits) {
  return millimetreUnit(unit) ? QStringLiteral("%1 mm").arg(millimetres, 0, 'g', digits)
                              : fieldLengthInUnit(millimetres, unit);
}

// A chip load with three significant digits, never as a power of ten
// ("0.0000787 in").
QString chipLoadText(double millimetres, const QString& unit) {
  if (millimetreUnit(unit)) {
    return QString::number(millimetres, 'g', 3) + QStringLiteral(" mm");
  }
  const double value = millimetres / lengthUnitSize(unit);
  const int decimals =
      value > 0.0 ? std::clamp(2 - static_cast<int>(std::floor(std::log10(value))), 0, 12) : 0;
  return plainDecimal(value, decimals) + QLatin1Char(' ') + unit;
}

// A length worked out by the simulation.
QString leftText(double millimetres, const QString& unit) {
  return readoutLength(millimetres, unit, shortNumber(millimetres) + QStringLiteral(" mm"));
}

QString volumeText(double cubicMillimetres, const QString& unit) {
  return millimetreUnit(unit) ? shortNumber(cubicMillimetres) + QStringLiteral(" mm³")
                              : volumeInUnit(cubicMillimetres, unit);
}

// Whether the unit's cutting speeds are in ft/min.
bool speedInFeet(const QString& unit) { return surfaceSpeedUnit(unit) == QLatin1String("ft/min"); }

constexpr double kMetresPerFoot = 0.3048;

double numberIn(const QJsonObject& object, const char* key) { return object.value(QLatin1String(key)).toDouble(); }

QString textIn(const QJsonObject& object, const char* key) { return object.value(QLatin1String(key)).toString(); }

} // namespace

QString calculatedText(const QString& material, const QJsonObject& answer, const QString& unit,
                       const QLocale& locale) {
  QString text = tr("Worked out for %1: cutting speed %2, chip load %3")
                     .arg(material, surfaceSpeedInUnit(numberIn(answer, "vc"), unit, locale),
                          chipLoadText(numberIn(answer, "chip_load"), unit));
  if (answer.value(QStringLiteral("power_kw")).isDouble()) {
    text += QCoreApplication::translate("mitcad::MainWindow", ", power %1 kW")
                .arg(locale.toString(numberIn(answer, "power_kw"), 'f', 1));
  }
  // The shop's own numbers used (calculator C1, the Cutting Data tab).
  if (answer.value(QStringLiteral("shop")).toBool()) {
    text += QCoreApplication::translate("mitcad::MainWindow", " (shop numbers)");
  }
  text += QLatin1Char('.');
  for (const QJsonValue& note : answer.value(QStringLiteral("notes")).toArray()) {
    text += QLatin1Char('\n') + camMessage(note.toString(), unit);
  }
  return text;
}

QString chamferUnderTipText(double tip, const QString& unit) {
  return tr("The chamfer must be wider than the tool's tip (%1).").arg(sizeText(tip, unit, 6));
}

QString chamferOverConeText(double diameter, const QString& unit) {
  return tr("The chamfer is wider than the tool's cone (%1): pick a bigger tool.").arg(sizeText(diameter, unit, 6));
}

QString useBottomText(double bottom, const QString& unit) { return tr("Use Bottom %1").arg(sizeText(bottom, unit, 10)); }

QString bottomFieldText(double bottom, const QString& unit) { return heightFieldText(bottom, unit); }

QString madeDrillName(double diameter, const QString& unit) { return tr("%1 drill").arg(sizeText(diameter, unit, 6)); }

QString madeDrillStatus(int number, double diameter, double fluteLength, const QString& unit) {
  return tr("Made T%1, a %2 drill with %3 of flute and a 118° point: check its lengths and holder in the CNC "
            "Libraries window.")
      .arg(QString::number(number), sizeText(diameter, unit, 6), sizeText(fluteLength, unit, 6));
}

QString holderFromBodyText(double gaugeLength, double diameter, int triangles, const QString& unit,
                           const QLocale& locale) {
  const auto length = [&](double millimetres) {
    return readoutLength(millimetres, unit, locale.toString(millimetres, 'f', 2) + QStringLiteral(" mm"));
  };
  return tr("Gauge length %1, largest diameter %2; its picture is the body (%3 triangles). Saved in your CAM library: "
            "a tool whose holder has this name uses it.\n\nName:")
      .arg(length(gaugeLength), length(diameter), locale.toString(triangles));
}

QString ownHolderText(const QJsonObject& holder, const QString& unit) {
  return tr("<b>%1</b><br>Your own holder (%2), saved from a body.<br>Gauge length %3, diameter %4.")
      .arg(textIn(holder, "name").toHtmlEscaped(),
           textIn(holder, "library") == QStringLiteral("design")
               ? QCoreApplication::translate("mitcad::CamLibrariesDialog", "in this design")
           : textIn(holder, "library") == QStringLiteral("project")
               ? QCoreApplication::translate("mitcad::CamLibrariesDialog", "in this project")
               : QCoreApplication::translate("mitcad::CamLibrariesDialog", "in your library"),
           fieldLengthInUnit(numberIn(holder, "gauge_length"), unit),
           fieldLengthInUnit(numberIn(holder, "diameter"), unit));
}

QString commonHolderText(const QJsonObject& holder, const QString& unit) {
  const QJsonArray grips = holder.value(QStringLiteral("grips")).toArray();
  return tr("<b>%1</b><br>Taper %2, %3 (%4).<br>Gauge length %5; grips %6 to %7; nose %8 long.")
      .arg(textIn(holder, "name").toHtmlEscaped(), textIn(holder, "taper").toHtmlEscaped(),
           textIn(holder, "system").toHtmlEscaped(),
           textIn(holder, "kind") == QStringLiteral("drill_chuck")
               ? QCoreApplication::translate("mitcad::CamLibrariesDialog", "drill chuck")
               : QCoreApplication::translate("mitcad::CamLibrariesDialog", "collet chuck"),
           fieldLengthInUnit(numberIn(holder, "gauge_length"), unit),
           // One unit for the range, at its end.
           fieldNumberInUnit(grips.at(0).toDouble(), unit), fieldLengthInUnit(grips.at(1).toDouble(), unit),
           fieldLengthInUnit(numberIn(holder, "nose_length"), unit));
}

QString copySpacingTooltip(const QString& unit) {
  return tr("From one copy to the next; empty: the stock's size along it plus %1").arg(fieldLengthInUnit(kCopyGap, unit));
}

QString rowSpacingTooltip(const QString& unit) {
  return tr("From one row to the next; empty: the stock's size along it plus %1").arg(fieldLengthInUnit(kCopyGap, unit));
}

QString spacingProblem(const QString& label, const QString& unit) {
  return tr("%1: give a distance more than zero, or leave it empty for the stock's size plus %2.")
      .arg(label, fieldLengthInUnit(kCopyGap, unit));
}

QString turnedLeftText(double left, const QString& cut, const QString& unit) {
  // The milling player's summary says the same (MainWindow::playCam).
  return QCoreApplication::translate("mitcad::MainWindow",
                                     "The turned part: at most %1 of material left over it. %2")
      .arg(leftText(left, unit), cut);
}

QString liveLeftText(LiveCuts cuts, double left, const QString& cut, const QString& unit) {
  QString text;
  switch (cuts) {
  case LiveCuts::SubSpindle:
    text = tr("The live tools on the sub-spindle: at most %1 left over the part's back. %2");
    break;
  case LiveCuts::Face:
    text = tr("The live tools on the face: at most %1 left over the part. %2");
    break;
  case LiveCuts::Plane:
    text = tr("The live tools on a plane: at most %1 left over the part. %2");
    break;
  case LiveCuts::Diameter:
    text = tr("The live tools on the diameter: at most %1 left over the part. %2");
    break;
  }
  return text.arg(leftText(left, unit), cut);
}

QString solidLeftText(double left, double gouge, const QString& unit) {
  return tr("In 3D: %1 left over the part, %2 of it cut away.").arg(volumeText(left, unit), volumeText(gouge, unit));
}

QString heightText(double height, const QString& unit) { return sizeText(height, unit, 10); }

QString heightFieldText(double height, const QString& unit) {
  return millimetreUnit(unit) ? sizeText(height, unit, 10) : exactLengthText(height, unit);
}

QString pickedHeightText(double height, const QString& unit) {
  return millimetreUnit(unit) ? QStringLiteral("%1 mm").arg(height, 0, 'f', 4) : exactLengthText(height, unit);
}

QString machinePositionText(double coordinate, const QString& unit) {
  return millimetreUnit(unit) ? QString::number(coordinate, 'g', QLocale::FloatingPointShortest) + QStringLiteral(" mm")
                              : exactLengthText(coordinate, unit);
}

QString stockSizeText(double size, const QString& unit) {
  return heightFieldText(std::round(size * 100.0) / 100.0, unit);
}

RoundBar smallestRoundBar(const std::array<double, 3>& size, const QString& axis) {
  // Up to 0.01 mm, so that the bodies still fit; what is within the model's
  // own limit (0.000001 mm) of one is that.
  const auto up = [](double millimetres) { return std::ceil(millimetres * 100.0 - 1e-4) / 100.0; };
  const std::size_t along = axis == QLatin1String("x") ? 0 : axis == QLatin1String("y") ? 1 : 2;
  RoundBar bar;
  bar.length = up(size[along]);
  bar.diameter = up(std::hypot(size[(along + 1) % 3], size[(along + 2) % 3]));
  // Lying, the box's corners touch the bar: its top is under the bar's.
  bar.topOffset = along == 2 ? 0.0 : (bar.diameter - size[2]) / 2.0;
  return bar;
}

QString originZTooltip(const QString& unit) {
  const QString known = millimetreUnit(unit) ? QStringLiteral("mm") : unit;
  const QString number = plainDecimal(niceLength(50.0, known), 4);
  return tr("The Z the work zero's place has: 0 makes it Z 0; -%1 puts Z 0 %2 in front of it")
      .arg(number, number + QLatin1Char(' ') + known);
}

QString drillOverText(double over, double hole, const QString& unit) {
  return tr("This drill is %1 over the Ø%2 holes. OK for clearance holes? Tick Accept Oversize.")
      .arg(sizeText(over, unit, 4), holeSizeText(hole, unit));
}

QString holeSizeText(double size, const QString& unit) {
  return millimetreUnit(unit) ? QString::number(size, 'g', 6) : fieldNumberInUnit(size, unit);
}

QString madeToolName(const QString& english, const QString& unit) {
  // The name is stored in the design and logged: ordinary spaces
  // (mitcad#6662).
  return millimetreUnit(unit) ? english : withPlainSpaces(camMessage(english, unit));
}

QString surfaceSpeedLabel(const QString& unit) {
  return speedInFeet(unit) ? QCoreApplication::translate("mitcad::MainWindow", "Surface Speed (ft/min)")
                           : QCoreApplication::translate("mitcad::MainWindow", "Surface Speed (m/min)");
}

QString surfaceSpeedTooltip(const QString& unit, bool drill) {
  // A Turn Drill's speed is at its drill, which stands still on centre.
  if (drill) {
    return speedInFeet(unit)
               ? QCoreApplication::translate("mitcad::MainWindow", "Feet per minute at the drill's diameter")
               : QCoreApplication::translate("mitcad::MainWindow", "Meters per minute at the drill's diameter");
  }
  return speedInFeet(unit)
             ? QCoreApplication::translate("mitcad::MainWindow",
                                           "Feet per minute at the cut, kept constant as the diameter changes")
             : QCoreApplication::translate("mitcad::MainWindow",
                                           "Meters per minute at the cut, kept constant as the diameter changes");
}

QString surfaceSpeedFieldText(double metresPerMinute, const QString& unit) {
  return speedInFeet(unit) ? plainDecimal(metresPerMinute / kMetresPerFoot, 6) : shortNumber(metresPerMinute);
}

double surfaceSpeedOfField(double value, const QString& unit) {
  return speedInFeet(unit) ? std::round(value * kMetresPerFoot * 1e6) / 1e6 : value;
}

QString surfaceSpeedToKeep(const QString& text, const QString& unit) {
  if (!speedInFeet(unit) || text.trimmed().isEmpty()) {
    return text;
  }
  bool number = false;
  const double value = text.toDouble(&number);
  return number ? plainDecimal(surfaceSpeedOfField(value, unit), 6)
                : QStringLiteral("(%1) * 0.3048").arg(text.trimmed());
}

QString surfaceSpeedKept(const QString& kept, const QString& unit) {
  if (!speedInFeet(unit) || kept.trimmed().isEmpty()) {
    return kept;
  }
  bool number = false;
  const double value = kept.toDouble(&number);
  return number ? surfaceSpeedFieldText(value, unit) : QStringLiteral("(%1) / 0.3048").arg(kept.trimmed());
}

QString metricTableText(const QString& unit) {
  return millimetreUnit(unit) ? QString()
                              : tr("This table is metric in every design: speeds in m/min, chip loads and feeds in "
                                   "millimeters.");
}

} // namespace mitcad::cam
