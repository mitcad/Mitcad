// SPDX-License-Identifier: MIT
// An optimized infill in words (mitcad#6068): see InfillResults.hpp.
#include "InfillResults.hpp"

#include <cmath>

#include <QCoreApplication>

namespace mitcad::simulate {
namespace {

// A count's wall loops, in the text's plural form.
QString wallLoops(int count) {
  return QCoreApplication::translate("SimulationInfill", "%n wall loop(s)", nullptr, count);
}

// A percentage to a tenth, without a needless zero: "15", "21.4".
QString percentNumber(double value) { return QString::number(std::round(value * 10.0) / 10.0, 'g', 6); }

QString shareNumber(double share) { return QString::number(std::lround(100.0 * share)); }

QString factorNumber(const QJsonValue& value) {
  return value.isDouble() ? QString::number(value.toDouble(), 'f', 2)
                          : QCoreApplication::translate("SimulationInfill", "none");
}

QJsonObject chosenOf(const QJsonObject& optimised) {
  for (const QJsonValue& value : optimised.value(QStringLiteral("tried")).toArray()) {
    if (value.toObject().value(QStringLiteral("chosen")).toBool()) {
      return value.toObject();
    }
  }
  return QJsonObject();
}

bool lowerSafety(const QJsonObject& optimised, const QString& which) {
  return optimised.value(QStringLiteral("lower_safety")).toArray().contains(which);
}

} // namespace

std::vector<InfillZone> infillZones(const QJsonArray& zones) {
  std::vector<InfillZone> out;
  for (const QJsonValue& value : zones) {
    const QJsonObject zone = value.toObject();
    const QJsonValue density = zone.value(QStringLiteral("density"));
    const QJsonValue share = zone.value(QStringLiteral("share"));
    if (density.isDouble() && share.isDouble()) {
      out.push_back({density.toDouble(), share.toDouble()});
    }
  }
  return out;
}

QStringList infillZoneLines(const std::vector<InfillZone>& zones) {
  QStringList lines;
  for (const InfillZone& zone : zones) {
    //: %1 a zone's infill density, %2 its share of the infill's volume.
    lines << QCoreApplication::translate("SimulationInfill", "%1 %: %2 % of the infill")
                 .arg(percentNumber(zone.density), shareNumber(zone.share));
  }
  return lines;
}

QStringList infillTriedLines(const QJsonObject& optimised) {
  QStringList lines;
  for (const QJsonValue& value : optimised.value(QStringLiteral("tried")).toArray()) {
    const QJsonObject tried = value.toObject();
    const QString loops = wallLoops(tried.value(QStringLiteral("wall_loops")).toInt());
    const QString outcome = tried.value(QStringLiteral("outcome")).toString();
    if (outcome == QStringLiteral("no_interior")) {
      lines << QCoreApplication::translate("SimulationInfill", "%1: no interior left").arg(loops);
      continue;
    }
    if (outcome == QStringLiteral("too_heavy")) {
      lines << QCoreApplication::translate("SimulationInfill", "%1: heavier than the budget").arg(loops);
      continue;
    }
    const QString name = tried.value(QStringLiteral("chosen")).toBool()
                             ? QCoreApplication::translate("SimulationInfill", "%1 (chosen)").arg(loops)
                             : loops;
    //: %1 the wall loops, %2 the mean infill density, %3 the stiffness beside the uniform infill's (1), %4 and %5 the lowest safety factors.
    lines << QCoreApplication::translate("SimulationInfill",
                                         "%1: infill %2 %, stiffness %3, safety %4 material, %5 layers")
                 .arg(name, percentNumber(tried.value(QStringLiteral("mean_density")).toDouble()),
                      factorNumber(tried.value(QStringLiteral("stiffness"))),
                      factorNumber(tried.value(QStringLiteral("min_material_safety"))),
                      factorNumber(tried.value(QStringLiteral("min_layer_safety"))));
  }
  return lines;
}

QStringList infillComparisonLines(const QJsonObject& optimised) {
  QStringList lines;
  const QJsonObject uniform = optimised.value(QStringLiteral("uniform")).toObject();
  const QJsonObject chosen = chosenOf(optimised);
  const double gain = 100.0 * optimised.value(QStringLiteral("stiffness_gain")).toDouble();
  const QString even = percentNumber(uniform.value(QStringLiteral("density")).toDouble());
  if (gain >= 0.0) {
    //: %1 percent, %2 the uniform infill's density.
    lines << QCoreApplication::translate("SimulationInfill", "%1 % stiffer than uniform %2 % infill of the same mass")
                 .arg(percentNumber(gain), even);
  } else {
    lines << QCoreApplication::translate("SimulationInfill",
                                         "%1 % less stiff than uniform %2 % infill of the same mass")
                 .arg(percentNumber(-gain), even);
  }
  const QString material = factorNumber(chosen.value(QStringLiteral("min_material_safety")));
  const QString materialEven = factorNumber(uniform.value(QStringLiteral("min_material_safety")));
  lines << (lowerSafety(optimised, QStringLiteral("material"))
                ? QCoreApplication::translate("SimulationInfill",
                                              "Material safety factor %1, lower than the uniform infill's %2")
                : QCoreApplication::translate("SimulationInfill", "Material safety factor %1, uniform infill %2"))
               .arg(material, materialEven);
  const QString layer = factorNumber(chosen.value(QStringLiteral("min_layer_safety")));
  const QString layerEven = factorNumber(uniform.value(QStringLiteral("min_layer_safety")));
  lines << (lowerSafety(optimised, QStringLiteral("layer"))
                ? QCoreApplication::translate("SimulationInfill",
                                              "Layer adhesion safety factor %1, lower than the uniform infill's %2")
                : QCoreApplication::translate("SimulationInfill", "Layer adhesion safety factor %1, uniform infill %2"))
               .arg(layer, layerEven);
  const QJsonObject estimate =
      optimised.value(QStringLiteral("estimate")).toObject().value(QStringLiteral("zones")).toObject();
  if (estimate.value(QStringLiteral("mass")).isDouble()) {
    //: %1 grams, %2 meters of filament.
    lines << QCoreApplication::translate("SimulationInfill", "Estimated mass %1 g, filament %2 m")
                 .arg(QString::number(estimate.value(QStringLiteral("mass")).toDouble(), 'f', 1),
                      QString::number(estimate.value(QStringLiteral("filament_length")).toDouble(), 'f', 1));
  }
  return lines;
}

QString infillNote(const QJsonObject& optimised) {
  if (optimised.isEmpty()) {
    return QString();
  }
  QStringList lines;
  lines << QCoreApplication::translate("SimulationInfill", "Optimized infill: %1")
               .arg(wallLoops(optimised.value(QStringLiteral("wall_loops")).toInt()));
  lines << infillZoneLines(infillZones(optimised.value(QStringLiteral("zones")).toArray()));
  lines << infillComparisonLines(optimised);
  lines << QCoreApplication::translate("SimulationInfill", "Wall loops tried:");
  lines << infillTriedLines(optimised);
  if (optimised.value(QStringLiteral("stopped")).toBool()) {
    lines << QCoreApplication::translate("SimulationInfill", "Stopped before the last count: Solve tries them all");
  }
  return lines.join(QLatin1Char('\n'));
}

QString infillProgressText(const QJsonObject& infill) {
  const int counts = infill.value(QStringLiteral("counts")).toInt();
  const int done = infill.value(QStringLiteral("done")).toInt();
  //: %1 the wall loops tried now, %2 its number among the %3 counts, %4 the design iteration.
  return QCoreApplication::translate("SimulationInfill", "infill with %1 (%2 of %3), iteration %4")
      .arg(wallLoops(infill.value(QStringLiteral("wall_loops")).toInt()))
      .arg(done < counts ? done + 1 : counts)
      .arg(counts)
      .arg(infill.value(QStringLiteral("iteration")).toInt());
}

QString infillLog(const QString& study, const QJsonObject& optimised) {
  if (optimised.isEmpty()) {
    return QString();
  }
  QStringList densities;
  for (const InfillZone& zone : infillZones(optimised.value(QStringLiteral("zones")).toArray())) {
    densities << percentNumber(zone.density);
  }
  QStringList tried;
  for (const QJsonValue& value : optimised.value(QStringLiteral("tried")).toArray()) {
    tried << QString::number(value.toObject().value(QStringLiteral("wall_loops")).toInt());
  }
  QStringList lower;
  for (const QJsonValue& value : optimised.value(QStringLiteral("lower_safety")).toArray()) {
    lower << value.toString();
  }
  return QStringLiteral("Simulation infill of %1: %2 wall loops, zones %3 %, stiffness gain %4, tried %5, lower safety %6")
      .arg(study)
      .arg(optimised.value(QStringLiteral("wall_loops")).toInt())
      .arg(densities.join(QLatin1Char(' ')))
      .arg(QString::number(optimised.value(QStringLiteral("stiffness_gain")).toDouble(), 'f', 3))
      .arg(tried.join(QLatin1Char(' ')),
           lower.isEmpty() ? QStringLiteral("none") : lower.join(QLatin1Char(' ')));
}

} // namespace mitcad::simulate
