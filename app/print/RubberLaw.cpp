// SPDX-License-Identifier: MIT
#include "RubberLaw.hpp"

#include <algorithm>
#include <cmath>
#include <vector>

#include <QCoreApplication>
#include <QJsonValue>
#include <QPointF>

#include "../simulate/SimulationUnits.hpp"

namespace mitcad {
namespace {

QString numberText(double value) { return QString::number(value, 'g', 4); }

// A share as a percentage: "3.2 %", "12 %", kept on one line.
QString shareText(double share) {
  const double percent = 100.0 * share;
  return simulate::withUnit(QString::number(percent, 'f', percent < 10.0 ? 1 : 0), QStringLiteral("%"));
}

std::vector<QPointF> pointsOf(const QJsonArray& points) {
  std::vector<QPointF> places;
  for (const QJsonValue& value : points) {
    const QJsonArray point = value.toArray();
    places.emplace_back(point.at(0).toDouble(), point.at(1).toDouble());
  }
  return places;
}

} // namespace

QStringList rubberConstants(const QString& law) {
  if (law == QStringLiteral("mooney_rivlin")) {
    return {QStringLiteral("c10"), QStringLiteral("c01")};
  }
  if (law == QStringLiteral("yeoh")) {
    return {QStringLiteral("c10"), QStringLiteral("c20"), QStringLiteral("c30")};
  }
  return {QStringLiteral("c10")};
}

QString rubberConstantName(const QString& key) {
  static const QStringList constants{QStringLiteral("c10"), QStringLiteral("c01"), QStringLiteral("c20"),
                                     QStringLiteral("c30")};
  return constants.contains(key) ? key.toUpper() : key;
}

QString rubberLawName(const QString& law) {
  if (law == QStringLiteral("mooney_rivlin")) {
    return QStringLiteral("Mooney–Rivlin");
  }
  return law == QStringLiteral("yeoh") ? QStringLiteral("Yeoh") : QCoreApplication::translate("RubberLaw", "Neo-Hookean");
}

RubberDraft RubberDraft::of(const QJsonObject& rubber) {
  RubberDraft draft;
  if (rubber.isEmpty()) {
    return draft;
  }
  draft.law = rubber.value(QStringLiteral("law")).toString(QStringLiteral("neo_hookean"));
  for (auto it = rubber.begin(); it != rubber.end(); ++it) {
    if (it.value().isDouble()) {
      draft.values.insert(it.key(), it.value().toDouble());
    }
  }
  draft.curve = rubber.value(QStringLiteral("curve")).toArray();
  draft.source = !draft.curve.isEmpty()                            ? QStringLiteral("curve")
                 : draft.values.contains(QStringLiteral("shore_a")) ? QStringLiteral("shore_a")
                                                                    : QStringLiteral("constants");
  return draft;
}

QStringList RubberDraft::fields() const {
  if (!isRubber()) {
    return {};
  }
  QStringList keys;
  if (source == QStringLiteral("shore_a")) {
    keys << QStringLiteral("shore_a");
  } else if (source == QStringLiteral("constants")) {
    keys << rubberConstants(law) << QStringLiteral("max_stretch");
  }
  keys << QStringLiteral("bulk_modulus");
  return keys;
}

QString RubberDraft::missing() const {
  if (!isRubber()) {
    return QString();
  }
  if (source == QStringLiteral("shore_a")) {
    return values.contains(QStringLiteral("shore_a"))
               ? QString()
               : QCoreApplication::translate("RubberLaw", "Type the Shore A hardness.");
  }
  const QStringList taken = rubberConstants(law);
  if (source == QStringLiteral("curve")) {
    // The undeformed point says nothing of the law.
    const auto loaded = std::count_if(curve.begin(), curve.end(), [](const QJsonValue& value) {
      return std::abs(value.toArray().at(0).toDouble() - 1.0) > 1e-9;
    });
    if (loaded >= taken.size()) {
      return QString();
    }
    return QCoreApplication::translate(
        "RubberLaw", "Add the points of a tensile test: this law needs at least %n besides the undeformed one.", nullptr,
        static_cast<int>(taken.size()));
  }
  QStringList names;
  for (const QString& key : taken) {
    if (!values.contains(key)) {
      names << rubberConstantName(key);
    }
  }
  if (names.isEmpty()) {
    return QString();
  }
  //: %1 the constants still missing: "C10, C01".
  return QCoreApplication::translate("RubberLaw", "Type the constants this law takes: %1.")
      .arg(names.join(QStringLiteral(", ")));
}

QJsonObject RubberDraft::rubber() const {
  QJsonObject rubber;
  if (!isRubber()) {
    return rubber;
  }
  rubber.insert(QStringLiteral("law"), law);
  for (const QString& key : fields()) {
    const auto found = values.constFind(key);
    if (found != values.constEnd()) {
      rubber.insert(key, found.value());
    }
  }
  if (source == QStringLiteral("curve")) {
    rubber.insert(QStringLiteral("curve"), curve);
  }
  return rubber;
}

QStringList rubberFitLines(const QJsonObject& fit) {
  QStringList lines;
  const QString unit = fit.value(QStringLiteral("unit")).toString();
  const auto stress = [&unit](const QJsonValue& value) { return simulate::withUnit(numberText(value.toDouble()), unit); };
  // Typed constants stand in their fields.
  if (fit.value(QStringLiteral("source")).toString() != QStringLiteral("constants")) {
    const QJsonObject constants = fit.value(QStringLiteral("constants")).toObject();
    QStringList found;
    for (const QString& key : rubberConstants(fit.value(QStringLiteral("law")).toString())) {
      found << QStringLiteral("%1 = %2").arg(rubberConstantName(key), stress(constants.value(key)));
    }
    lines << found.join(QStringLiteral(", "));
  }
  const QJsonValue deviation = fit.value(QStringLiteral("deviation"));
  if (deviation.isDouble()) {
    lines << QCoreApplication::translate("RubberLaw", "At most %1 from the measured points")
                 .arg(shareText(deviation.toDouble()));
  }
  QStringList laws;
  for (const QJsonValue& value : fit.value(QStringLiteral("laws")).toArray()) {
    const QJsonObject law = value.toObject();
    const QString name = rubberLawName(law.value(QStringLiteral("law")).toString());
    laws << (law.value(QStringLiteral("deviation")).isDouble()
                 ? QStringLiteral("%1 %2").arg(name, shareText(law.value(QStringLiteral("deviation")).toDouble()))
                 //: %1 a law that cannot follow the measured points.
                 : QCoreApplication::translate("RubberLaw", "%1 not usable").arg(name));
  }
  if (!laws.isEmpty()) {
    //: %1 the laws with their deviations: "Neo-Hookean 12 %, Yeoh 0.4 %".
    lines << QCoreApplication::translate("RubberLaw", "Each law's distance: %1").arg(laws.join(QStringLiteral(", ")));
  }
  const QJsonValue holds = fit.value(QStringLiteral("holds_to"));
  lines << (holds.isDouble()
                ? QCoreApplication::translate("RubberLaw", "Holds to a stretch of %1").arg(numberText(holds.toDouble()))
                : QCoreApplication::translate("RubberLaw",
                                              "Not known to which stretch it holds: a study cannot warn past it"));
  lines << QCoreApplication::translate("RubberLaw", "Young's modulus at a small stretch: %1")
               .arg(stress(fit.value(QStringLiteral("youngs_modulus"))));
  return lines;
}

QString rubberEstimateWarning(const QJsonObject& fit, const QString& source) {
  if (!fit.value(QStringLiteral("estimate")).toBool()) {
    return QString();
  }
  //: %1 the publication the relation is from.
  return QCoreApplication::translate(
             "RubberLaw", "A rough estimate from the hardness (%1). Give measured values for results to rely on.")
      .arg(source);
}

NoteChart rubberFitChart(const QJsonObject& fit) {
  NoteChart chart;
  const QJsonArray measured = fit.value(QStringLiteral("measured")).toArray();
  const QJsonArray fitted = fit.value(QStringLiteral("fitted")).toArray();
  if (measured.isEmpty() || fitted.isEmpty()) {
    return chart;
  }
  chart.xTitle = QCoreApplication::translate("RubberLaw", "Stretch");
  chart.yTitle =
      QCoreApplication::translate("RubberLaw", "Nominal stress (%1)").arg(fit.value(QStringLiteral("unit")).toString());
  // The points as rings, the law the solid line over them.
  NoteChartSeries points;
  points.name = QCoreApplication::translate("RubberLaw", "Measured");
  points.marks = pointsOf(measured);
  NoteChartSeries law;
  law.name = rubberLawName(fit.value(QStringLiteral("law")).toString());
  law.points = pointsOf(fitted);
  chart.series = {points, law};
  return chart;
}

} // namespace mitcad
