// SPDX-License-Identifier: MIT
// The External Flow Results panel's streamlines' look and its two charts
// (mitcad#8145): see AirflowCurves.hpp.
#include "AirflowCurves.hpp"

#include <algorithm>
#include <utility>

#include <QCoreApplication>
#include <QJsonArray>
#include <QStringList>

#include "FlowStudy.hpp"

namespace mitcad::simulate {
namespace {

// The bodies a chart shows: six curves are told apart by their dashes.
constexpr int kMostBodies = 3;
// The widest line and the narrowest.
constexpr double kNarrowest = 0.5;
constexpr double kWidest = 10.0;

QString text(const char* source) { return QCoreApplication::translate("AirflowStudy", source); }

// A side of a body's section: a wing's upper and lower one, or the way it
// faces where the plane lies flat.
QString sideName(const QString& side) {
  if (side == QLatin1String("upper")) {
    return text(QT_TRANSLATE_NOOP("AirflowStudy", "Upper side"));
  }
  if (side == QLatin1String("lower")) {
    return text(QT_TRANSLATE_NOOP("AirflowStudy", "Lower side"));
  }
  // "+x": "+X side", with a minus sign as the Direction choices have it.
  QString way = side.toUpper();
  way.replace(QLatin1Char('-'), QChar(0x2212));
  //: %1 an axis of the design and a way along it: "+X", "−Y".
  return text(QT_TRANSLATE_NOOP("AirflowStudy", "%1 side")).arg(way);
}

} // namespace

FlowLineLook airflowLineLook(const QJsonObject& display) {
  FlowLineLook look;
  look.width = std::clamp(display.value(QStringLiteral("thickness")).toDouble(look.width), kNarrowest, kWidest);
  look.opacity = std::clamp(display.value(QStringLiteral("opacity")).toDouble(100.0), 0.0, 100.0) / 100.0;
  look.arrows = display.value(QStringLiteral("arrows")).toBool();
  return look;
}

ResultCurve airflowSectionCurve(const QJsonObject& answer) {
  ResultCurve out;
  if (!answer.value(QStringLiteral("solved")).toBool()) {
    return out;
  }
  if (!answer.value(QStringLiteral("along_flow")).toBool(true)) {
    out.text = text(QT_TRANSLATE_NOOP(
        "AirflowStudy", "The section stands square to the flow: a body's front and end are not in it."));
    return out;
  }
  const QJsonArray bodies = answer.value(QStringLiteral("bodies")).toArray();
  if (bodies.isEmpty()) {
    out.text = text(QT_TRANSLATE_NOOP("AirflowStudy", "The section cuts no body."));
    return out;
  }
  out.chart.xTitle = text(QT_TRANSLATE_NOOP("AirflowStudy", "Place along the flow"));
  out.chart.yTitle = text(QT_TRANSLATE_NOOP("AirflowStudy", "Pressure coefficient"));
  out.chart.yTurned = true;
  out.chart.gaps = true;
  QStringList lines;
  for (qsizetype i = 0; i < std::min<qsizetype>(bodies.size(), kMostBodies); ++i) {
    const QJsonObject body = bodies.at(i).toObject();
    const QString name = body.value(QStringLiteral("name")).toString();
    for (const QJsonValue& value : body.value(QStringLiteral("sides")).toArray()) {
      const QJsonObject side = value.toObject();
      NoteChartSeries series;
      series.points = curvePoints(side.value(QStringLiteral("place")).toArray(),
                                  side.value(QStringLiteral("pressure_coefficient")).toArray());
      if (series.points.empty()) {
        continue;
      }
      const QString which = sideName(side.value(QStringLiteral("side")).toString());
      //: A curve's name: %1 the body, %2 its side ("Upper side").
      series.name = bodies.size() == 1 ? which
                                       : text(QT_TRANSLATE_NOOP("AirflowStudy", "%1: %2")).arg(name, which);
      out.chart.series.push_back(std::move(series));
    }
    const QJsonValue low = body.value(QStringLiteral("lowest")).toObject().value(QStringLiteral("pressure_coefficient"));
    const QJsonValue high =
        body.value(QStringLiteral("highest")).toObject().value(QStringLiteral("pressure_coefficient"));
    const QString said =
        low.isDouble() && high.isDouble()
            ? lowestAndHighest(localNumber(low.toDouble(), 2), localNumber(high.toDouble(), 2))
            : text(QT_TRANSLATE_NOOP("AirflowStudy", "The flow's cells do not reach this body."));
    lines << (bodies.size() == 1 ? said : text(QT_TRANSLATE_NOOP("AirflowStudy", "%1: %2")).arg(name, said));
  }
  if (bodies.size() > kMostBodies) {
    //: %Ln how many bodies the plane cuts, %1 how many of them the chart shows.
    lines << QCoreApplication::translate("AirflowStudy", "The section cuts %Ln body(s); the chart shows the first %1.",
                                         nullptr, static_cast<int>(bodies.size()))
                 .arg(kMostBodies);
  }
  out.text = lines.join(QLatin1Char('\n'));
  return out;
}

ResultCurve airflowPathCurve(const QJsonObject& answer, const Units& units) {
  const bool speed = answer.value(QStringLiteral("quantity")).toString() == QLatin1String("air_speed");
  return pathCurve(answer,
                   speed ? text(QT_TRANSLATE_NOOP("AirflowStudy", "Flow speed"))
                         : text(QT_TRANSLATE_NOOP("AirflowStudy", "Pressure")),
                   flowUnit(answer.value(QStringLiteral("unit")).toString(), units, QStringLiteral("airflow")),
                   units.length,
                   text(QT_TRANSLATE_NOOP("AirflowStudy", "The path lies in the bodies or outside the solved flow.")));
}

} // namespace mitcad::simulate
