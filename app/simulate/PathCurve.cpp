// SPDX-License-Identifier: MIT
// The chart of a result along a path and the path in the view (mitcad#8145):
// see PathCurve.hpp.
#include "PathCurve.hpp"

#include <algorithm>
#include <limits>
#include <utility>

#include <QCoreApplication>

namespace mitcad::simulate {
namespace {

std::vector<FlowPoint3> placesOf(const QJsonArray& flat) {
  std::vector<FlowPoint3> places;
  places.reserve(static_cast<std::size_t>(flat.size() / 3));
  for (qsizetype i = 0; i + 2 < flat.size(); i += 3) {
    places.push_back({flat.at(i).toDouble(), flat.at(i + 1).toDouble(), flat.at(i + 2).toDouble()});
  }
  return places;
}

} // namespace

std::vector<QPointF> curvePoints(const QJsonArray& across, const QJsonArray& up) {
  std::vector<QPointF> points;
  const qsizetype count = std::min(across.size(), up.size());
  points.reserve(static_cast<std::size_t>(count));
  for (qsizetype i = 0; i < count; ++i) {
    points.emplace_back(across.at(i).toDouble(), up.at(i).toDouble(std::numeric_limits<double>::quiet_NaN()));
  }
  return points;
}

QString lowestAndHighest(const QString& low, const QString& high) {
  //: The values of a curve, with their units where they have one.
  return QCoreApplication::translate("SimulationPath", "Lowest %1, highest %2").arg(low, high);
}

ResultCurve pathCurve(const QJsonObject& answer, const QString& name, const QuantityUnit& unit,
                      const QuantityUnit& length, const QString& nothing) {
  ResultCurve out;
  if (!answer.value(QStringLiteral("solved")).toBool()) {
    return out;
  }
  const QJsonValue low = answer.value(QStringLiteral("min"));
  const QJsonValue high = answer.value(QStringLiteral("max"));
  if (!low.isDouble() || !high.isDouble()) {
    out.text = nothing;
    return out;
  }
  const auto title = [](const QString& what, const QString& in) {
    //: A chart's axis: %1 what it shows, %2 its unit.
    return in.isEmpty() ? what : QCoreApplication::translate("SimulationPath", "%1 (%2)").arg(what, in);
  };
  out.chart.xTitle = title(QCoreApplication::translate("SimulationPath", "Distance along the path"), length.name);
  out.chart.yTitle = title(name, unit.name);
  out.chart.gaps = true;
  NoteChartSeries series;
  series.points = curvePoints(answer.value(QStringLiteral("distance")).toArray(),
                              answer.value(QStringLiteral("values")).toArray());
  for (QPointF& point : series.points) {
    point = QPointF(toShown(point.x(), length), toShown(point.y(), unit));
  }
  out.chart.series.push_back(std::move(series));
  out.text = lowestAndHighest(legendValue(toShown(low.toDouble(), unit), unit.name),
                              legendValue(toShown(high.toDouble(), unit), unit.name));
  return out;
}

void markPath(FlowScene& scene, const QJsonObject& answer) {
  scene.path = placesOf(answer.value(QStringLiteral("points")).toArray());
  scene.pathAtRest.clear();
  std::vector<FlowPoint3> drawn = placesOf(answer.value(QStringLiteral("drawn")).toArray());
  if (!drawn.empty() && drawn.size() == scene.path.size()) {
    scene.pathAtRest = std::exchange(scene.path, std::move(drawn));
  }
  if (scene.path.empty()) {
    return;
  }
  FlowMark start;
  start.kind = FlowMark::Kind::Ring;
  start.at = scene.path.front();
  //: Beside the first point of a path in the view.
  start.caption = QCoreApplication::translate("SimulationPath", "Start");
  scene.marks.push_back(start);
}

bool isContactQuantity(const QString& quantity) { return quantity.startsWith(QLatin1String("contact_")); }

} // namespace mitcad::simulate
