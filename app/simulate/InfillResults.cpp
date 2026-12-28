// SPDX-License-Identifier: MIT
// An optimized infill in words (mitcad#6068): see InfillResults.hpp.
#include "InfillResults.hpp"

#include <cmath>

#include <QChar>
#include <QCoreApplication>

#include "LightestResults.hpp"
#include "SimulationUnits.hpp"

namespace mitcad::simulate {
namespace {

// A percentage to a tenth, without a needless zero: "15", "21.4".
QString percentNumber(double value) { return QString::number(std::round(value * 10.0) / 10.0, 'g', 6); }

// The same with its sign, as a person reads it: "21.4 %".
QString percentText(double value) { return withUnit(percentNumber(value), QStringLiteral("%")); }

QString shareText(double share) { return withUnit(QString::number(std::lround(100.0 * share)), QStringLiteral("%")); }

// A stiffness or a safety factor; one the results do not have is a dash in
// every language, no word put into a sentence (mitcad#7143).
QString factorNumber(const QJsonValue& value) {
  return value.isDouble() ? QString::number(value.toDouble(), 'f', 2) : QString(QChar(0x2013));
}

QJsonObject chosenOf(const QJsonObject& optimised) {
  for (const QJsonValue& value : optimised.value(QStringLiteral("tried")).toArray()) {
    if (value.toObject().value(QStringLiteral("chosen")).toBool()) {
      return value.toObject();
    }
  }
  return QJsonObject();
}

// The search for the lightest print (mitcad#6645); empty for the stiffest.
QJsonObject lightestOf(const QJsonObject& optimised) {
  return optimised.value(QStringLiteral("lightest")).toObject();
}

QString gramsText(const QJsonValue& mass) {
  return withUnit(localNumber(mass.toDouble(), 1), QStringLiteral("g"));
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
    //: %1 a zone's infill density, %2 its share of the infill's volume, both with their percent sign ("15 %").
    lines << QCoreApplication::translate("SimulationInfill", "%1: %2 of the infill")
                 .arg(percentText(zone.density), shareText(zone.share));
  }
  return lines;
}

QStringList infillTriedLines(const QJsonObject& optimised) {
  QStringList lines;
  const bool lightest = !lightestOf(optimised).isEmpty();
  for (const QJsonValue& value : optimised.value(QStringLiteral("tried")).toArray()) {
    const QJsonObject tried = value.toObject();
    const int loops = tried.value(QStringLiteral("wall_loops")).toInt();
    const QString outcome = tried.value(QStringLiteral("outcome")).toString();
    if (outcome == QStringLiteral("no_interior")) {
      lines << QCoreApplication::translate("SimulationInfill", "%n wall loop(s): no interior left", nullptr, loops);
      continue;
    }
    if (outcome == QStringLiteral("too_heavy")) {
      lines << QCoreApplication::translate("SimulationInfill", "%n wall loop(s): heavier than the budget", nullptr,
                                           loops);
      continue;
    }
    const QString density = percentText(tried.value(QStringLiteral("mean_density")).toDouble());
    const QString material = factorNumber(tried.value(QStringLiteral("min_material_safety")));
    const QString layers = factorNumber(tried.value(QStringLiteral("min_layer_safety")));
    if (outcome == QStringLiteral("not_lighter")) {
      //: %1 a mass with its unit ("14.2 g").
      lines << QCoreApplication::translate("SimulationInfill",
                                           "%n wall loop(s): not lighter, %1 even at the lowest infill", nullptr, loops)
                   .arg(gramsText(tried.value(QStringLiteral("mass"))));
      continue;
    }
    if (outcome == QStringLiteral("too_weak")) {
      //: %1 a mass with its unit ("14.2 g"), %2 and %3 the lowest safety factors.
      lines << QCoreApplication::translate(
                   "SimulationInfill",
                   "%n wall loop(s): does not hold even at the highest infill, %1, safety %2 material, %3 layers",
                   nullptr, loops)
                   .arg(gramsText(tried.value(QStringLiteral("mass"))), material, layers);
      continue;
    }
    const bool isChosen = tried.value(QStringLiteral("chosen")).toBool();
    if (lightest) {
      const QString mass = gramsText(tried.value(QStringLiteral("mass")));
      if (isChosen) {
        //: %1 the mass with its unit, %2 the mean infill density with its percent sign, %3 and %4 the lowest safety factors.
        lines << QCoreApplication::translate(
                     "SimulationInfill",
                     "%n wall loop(s) (chosen): holds, %1, infill %2, safety %3 material, %4 layers", nullptr, loops)
                     .arg(mass, density, material, layers);
      } else {
        //: %1 the mass with its unit, %2 the mean infill density with its percent sign, %3 and %4 the lowest safety factors.
        lines << QCoreApplication::translate("SimulationInfill",
                                             "%n wall loop(s): holds, %1, infill %2, safety %3 material, %4 layers",
                                             nullptr, loops)
                     .arg(mass, density, material, layers);
      }
      continue;
    }
    const QString stiffness = factorNumber(tried.value(QStringLiteral("stiffness")));
    if (isChosen) {
      //: %1 the mean infill density with its percent sign, %2 the stiffness beside the uniform infill's (1), %3 and %4 the lowest safety factors.
      lines << QCoreApplication::translate(
                   "SimulationInfill",
                   "%n wall loop(s) (chosen): infill %1, stiffness %2, safety %3 material, %4 layers", nullptr, loops)
                   .arg(density, stiffness, material, layers);
    } else {
      //: %1 the mean infill density with its percent sign, %2 the stiffness beside the uniform infill's (1), %3 and %4 the lowest safety factors.
      lines << QCoreApplication::translate("SimulationInfill",
                                           "%n wall loop(s): infill %1, stiffness %2, safety %3 material, %4 layers",
                                           nullptr, loops)
                   .arg(density, stiffness, material, layers);
    }
  }
  return lines;
}

namespace {

// The print's estimate of its mass and filament; none while a print value is
// missing.
QStringList estimateLines(const QJsonObject& optimised) {
  const QJsonObject estimate =
      optimised.value(QStringLiteral("estimate")).toObject().value(QStringLiteral("zones")).toObject();
  if (!estimate.value(QStringLiteral("mass")).isDouble()) {
    return {};
  }
  //: %1 the mass with its unit ("12.3 g"), %2 the filament's length with its unit ("4.1 m").
  return {QCoreApplication::translate("SimulationInfill", "Estimated mass %1, filament %2")
              .arg(withUnit(QString::number(estimate.value(QStringLiteral("mass")).toDouble(), 'f', 1),
                            QStringLiteral("g")),
                   withUnit(QString::number(estimate.value(QStringLiteral("filament_length")).toDouble(), 'f', 1),
                            QStringLiteral("m")))};
}

} // namespace

QStringList infillComparisonLines(const QJsonObject& optimised) {
  // The lightest print: how much less plastic it takes (mitcad#6645); its
  // safety factors stand beside the wanted one in lightestLines.
  if (!lightestOf(optimised).isEmpty()) {
    return lessPlasticLines(optimised) + estimateLines(optimised);
  }
  QStringList lines;
  const QJsonObject uniform = optimised.value(QStringLiteral("uniform")).toObject();
  const QJsonObject chosen = chosenOf(optimised);
  const double gain = 100.0 * optimised.value(QStringLiteral("stiffness_gain")).toDouble();
  const QString even = percentText(uniform.value(QStringLiteral("density")).toDouble());
  if (gain >= 0.0) {
    //: %1 how much stiffer, %2 the uniform infill's density, both with their percent sign ("18 %").
    lines << QCoreApplication::translate("SimulationInfill", "%1 stiffer than uniform %2 infill of the same mass")
                 .arg(percentText(gain), even);
  } else {
    //: %1 how much less stiff, %2 the uniform infill's density, both with their percent sign ("18 %").
    lines << QCoreApplication::translate("SimulationInfill", "%1 less stiff than uniform %2 infill of the same mass")
                 .arg(percentText(-gain), even);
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
  lines << estimateLines(optimised);
  return lines;
}

QString infillNote(const QJsonObject& optimised) {
  if (optimised.isEmpty()) {
    return QString();
  }
  QStringList lines;
  const bool lightest = !lightestOf(optimised).isEmpty();
  const int loops = optimised.value(QStringLiteral("wall_loops")).toInt();
  lines << (lightest
                ? QCoreApplication::translate("SimulationInfill", "Lightest print: %n wall loop(s)", nullptr, loops)
                : QCoreApplication::translate("SimulationInfill", "Optimized infill: %n wall loop(s)", nullptr, loops));
  lines << infillZoneLines(infillZones(optimised.value(QStringLiteral("zones")).toArray()));
  lines << infillComparisonLines(optimised);
  lines << QCoreApplication::translate("SimulationInfill", "Wall loops tried:");
  lines << infillTriedLines(optimised);
  // How the search for the lightest ended stands with its numbers.
  if (!lightest && optimised.value(QStringLiteral("stopped")).toBool()) {
    lines << QCoreApplication::translate("SimulationInfill", "Stopped before the last count: Solve tries them all");
  }
  return lines.join(QLatin1Char('\n'));
}

QString infillSolvingText(const QString& study, const QJsonObject& infill) {
  const int counts = infill.value(QStringLiteral("counts")).toInt();
  const int done = infill.value(QStringLiteral("done")).toInt();
  const int loops = infill.value(QStringLiteral("wall_loops")).toInt();
  const QString tried = QString::number(done < counts ? done + 1 : counts);
  const QString of = QString::number(counts);
  const QString iteration = QString::number(infill.value(QStringLiteral("iteration")).toInt());
  // The lightest print's rounds (mitcad#6645); the mass and the safety factor
  // are left out until both are known.
  const QJsonObject lightest = infill.value(QStringLiteral("lightest")).toObject();
  if (!lightest.isEmpty()) {
    const int round = lightest.value(QStringLiteral("round")).toInt();
    const QString rounds = QString::number(lightest.value(QStringLiteral("rounds")).toInt());
    const QJsonValue mass = lightest.value(QStringLiteral("mass"));
    const QJsonValue factor = lightest.value(QStringLiteral("safety_factor"));
    if (!mass.isDouble() || !factor.isDouble()) {
      if (round == 0) {
        //: %1 the study, %n the wall loops tried now, %2 the number of this try among the %3 counts.
        return QCoreApplication::translate(
                   "SimulationInfill",
                   "Solving %1: infill with %n wall loop(s) (%2 of %3), prints of one infill density", nullptr, loops)
            .arg(study, tried, of);
      }
      //: %1 the study, %n the wall loops tried now, %2 the number of this try among the %3 counts, %4 of %5 the
      //: rounds, %6 the design iteration.
      return QCoreApplication::translate(
                 "SimulationInfill",
                 "Solving %1: infill with %n wall loop(s) (%2 of %3), round %4 of %5, iteration %6", nullptr, loops)
          .arg(study, tried, of, QString::number(round), rounds, iteration);
    }
    const QString safety = localNumber(factor.toDouble(), 2);
    if (round == 0) {
      //: %1 the study, %n the wall loops tried now, %2 the number of this try among the %3 counts, %4 the mass with
      //: its unit ("23.4 g").
      return QCoreApplication::translate("SimulationInfill",
                                         "Solving %1: infill with %n wall loop(s) (%2 of %3), prints of one infill "
                                         "density, %4 so far, safety factor %5",
                                         nullptr, loops)
          .arg(study, tried, of, gramsText(mass), safety);
    }
    //: %1 the study, %n the wall loops tried now, %2 the number of this try among the %3 counts, %4 of %5 the
    //: rounds, %6 the design iteration, %7 the mass with its unit ("23.4 g").
    return QCoreApplication::translate("SimulationInfill",
                                       "Solving %1: infill with %n wall loop(s) (%2 of %3), round %4 of %5, "
                                       "iteration %6, %7 so far, safety factor %8",
                                       nullptr, loops)
        .arg(study, tried, of, QString::number(round), rounds, iteration, gramsText(mass), safety);
  }
  //: %1 the study, %n the wall loops tried now, %2 the number of this try among the %3 counts, %4 the design
  //: iteration.
  return QCoreApplication::translate("SimulationInfill",
                                     "Solving %1: infill with %n wall loop(s) (%2 of %3), iteration %4", nullptr,
                                     loops)
      .arg(study, tried, of, iteration);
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
