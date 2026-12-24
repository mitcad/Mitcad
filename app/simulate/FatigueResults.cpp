// SPDX-License-Identifier: MIT
// A fatigue study's answers in words, tables and a chart (mitcad#6150): see
// FatigueResults.hpp.
#include "FatigueResults.hpp"

#include <algorithm>
#include <cmath>
#include <vector>

#include <QCoreApplication>
#include <QPointF>
#include <QStringList>

namespace mitcad::simulate {
namespace {

// The longest life told, and the largest safety factor (the model's
// MOST_LIFE and MOST_SAFETY).
constexpr double kMostLife = 1e9;
constexpr double kMostSafety = 100.0;

// Three digits, a large number in full.
QString shortNumber(double value) { return value >= 999.5 ? cyclesText(value) : QString::number(value, 'g', 3); }

// A safety factor or how many times over the cycles last.
QString times(double value, double most) {
  return value >= most * (1.0 - 1e-9)
             ? QCoreApplication::translate("SimulationFatigue", "%1 or more").arg(shortNumber(most))
             : shortNumber(value);
}

void addLine(NoteTable& table, const QString& name, const QStringList& cells) {
  NoteTable::Line line;
  line.name = name;
  line.cells = cells;
  table.lines.push_back(line);
}

std::vector<QPointF> curvePoints(const QJsonValue& points, const QuantityUnit& unit) {
  std::vector<QPointF> read;
  for (const QJsonValue& value : points.toArray()) {
    const QJsonArray point = value.toArray();
    const double cycles = point.at(0).toDouble();
    const double stress = point.at(1).toDouble();
    if (cycles > 0.0 && stress > 0.0) {
      read.emplace_back(cycles, toShown(stress, unit));
    }
  }
  return read;
}

} // namespace

QString lifeText(const QJsonValue& life) {
  if (!life.isDouble()) {
    return QCoreApplication::translate("SimulationFatigue", "without end");
  }
  const double cycles = life.toDouble();
  if (cycles < 1.0) {
    return QCoreApplication::translate("SimulationFatigue", "under one cycle");
  }
  if (cycles > kMostLife) {
    return QCoreApplication::translate("SimulationFatigue", "over %1")
        .arg(legendValue(kMostLife, QStringLiteral("cycles")));
  }
  return legendValue(cycles, QStringLiteral("cycles"));
}

QString stressText(const QJsonValue& stress, const Units& units) {
  return stress.isDouble() ? legendValue(toShown(stress.toDouble(), units.stress), units.stress.name)
                           : QString(QChar(0x2013));
}

NoteTable factorTable(const QJsonObject& curve, const Units& units) {
  NoteTable table;
  if (curve.isEmpty()) {
    return table;
  }
  const QJsonObject factors = curve.value(QStringLiteral("factors")).toObject();
  const auto factor = [&factors](const char* key, const QString& sign) {
    return QStringLiteral("%1 %2").arg(sign, shortNumber(factors.value(QLatin1String(key)).toDouble(1.0)));
  };
  const QString multiplied(QChar(0x00D7));
  const QString divided(QChar(0x00F7));
  addLine(table, QCoreApplication::translate("SimulationFatigue", "Smooth specimen's endurance limit"),
          {stressText(curve.value(QStringLiteral("specimen_limit")), units)});
  addLine(table, QCoreApplication::translate("SimulationFatigue", "Surface finish"), {factor("finish", multiplied)});
  addLine(table, QCoreApplication::translate("SimulationFatigue", "Size"), {factor("size", multiplied)});
  addLine(table, QCoreApplication::translate("SimulationFatigue", "Kind of loading"), {factor("loading", multiplied)});
  addLine(table, QCoreApplication::translate("SimulationFatigue", "Reliability"), {factor("reliability", multiplied)});
  addLine(table, QCoreApplication::translate("SimulationFatigue", "Notch"), {factor("notch", divided)});
  addLine(table, QCoreApplication::translate("SimulationFatigue", "Part's endurance limit"),
          {stressText(curve.value(QStringLiteral("part_limit")), units)});
  return table;
}

NoteTable fatigueNumbers(const QJsonObject& body, const Units& units) {
  NoteTable table;
  if (body.isEmpty()) {
    return table;
  }
  addLine(table, QCoreApplication::translate("SimulationFatigue", "Life"),
          {lifeText(body.value(QStringLiteral("life")))});
  const QJsonValue repeats = body.value(QStringLiteral("repeats"));
  if (repeats.isDouble()) {
    addLine(table, QCoreApplication::translate("SimulationFatigue", "Lasts the load cycles"),
            {QCoreApplication::translate("SimulationFatigue", "%1 times").arg(times(repeats.toDouble(), kMostLife))});
  }
  addLine(table, QCoreApplication::translate("SimulationFatigue", "Damage"),
          {shortNumber(body.value(QStringLiteral("damage")).toDouble())});
  addLine(table, QCoreApplication::translate("SimulationFatigue", "Fatigue safety factor"),
          {times(body.value(QStringLiteral("safety_factor")).toDouble(), kMostSafety)});
  // What the first load may grow to before the material yields.
  const QJsonValue yields = body.value(QStringLiteral("yield_safety_factor"));
  if (yields.isDouble()) {
    addLine(table, QCoreApplication::translate("SimulationFatigue", "Safety factor against yielding"),
            {times(yields.toDouble(), kMostSafety)});
  }
  addLine(table, QCoreApplication::translate("SimulationFatigue", "Largest von Mises stress"),
          {stressText(body.value(QStringLiteral("largest_stress")), units)});
  addLine(table, QCoreApplication::translate("SimulationFatigue", "Material"),
          {body.value(QStringLiteral("curve")).toObject().value(QStringLiteral("material")).toString()});
  return table;
}

NoteTable eventTable(const QJsonObject& body, const Units& units) {
  NoteTable table;
  const QJsonArray events = body.value(QStringLiteral("events")).toArray();
  if (events.isEmpty()) {
    return table;
  }
  table.columns << QCoreApplication::translate("SimulationFatigue", "Cycles")
                << QCoreApplication::translate("SimulationFatigue", "Amplitude")
                << QCoreApplication::translate("SimulationFatigue", "Mean")
                << QCoreApplication::translate("SimulationFatigue", "Life")
                << QCoreApplication::translate("SimulationFatigue", "Damage");
  for (const QJsonValue& value : events) {
    const QJsonObject event = value.toObject();
    addLine(table, event.value(QStringLiteral("name")).toString(),
            {cyclesText(event.value(QStringLiteral("cycles")).toDouble()),
             stressText(event.value(QStringLiteral("amplitude")), units),
             stressText(event.value(QStringLiteral("mean")), units), lifeText(event.value(QStringLiteral("life"))),
             shortNumber(event.value(QStringLiteral("damage")).toDouble())});
  }
  return table;
}

NoteChart snChart(const QJsonObject& curve, const QJsonArray& events, const Units& units) {
  NoteChart chart;
  NoteChartSeries specimen;
  NoteChartSeries part;
  specimen.name = QCoreApplication::translate("SimulationFatigue", "Smooth specimen");
  specimen.points = curvePoints(curve.value(QStringLiteral("specimen")), units.stress);
  part.name = QCoreApplication::translate("SimulationFatigue", "Part");
  part.points = curvePoints(curve.value(QStringLiteral("part")), units.stress);
  if (specimen.points.empty() || part.points.empty()) {
    return chart;
  }
  // Where the levels at the endurance limits end: about a power of ten past
  // the curves' last points and the events' lives.
  double end = std::max(specimen.points.back().x(), part.points.back().x());
  for (const QJsonValue& value : events) {
    end = std::max(end, std::min(value.toObject().value(QStringLiteral("life")).toDouble(), kMostLife));
  }
  end = std::pow(10.0, std::ceil(std::log10(end) + 0.5));
  const auto level = [&curve, &units, end](NoteChartSeries& series, const char* key) {
    const double limit = curve.value(QLatin1String(key)).toDouble();
    if (limit > 0.0) {
      series.points.emplace_back(end, toShown(limit, units.stress));
    }
  };
  level(specimen, "specimen_limit");
  level(part, "part_limit");
  for (const QJsonValue& value : events) {
    const QJsonObject event = value.toObject();
    const double reversed = event.value(QStringLiteral("reversed")).toDouble();
    if (reversed > 0.0) {
      const QJsonValue life = event.value(QStringLiteral("life"));
      const double cycles = life.isDouble() ? std::clamp(life.toDouble(), 1.0, end) : end;
      part.marks.emplace_back(cycles, toShown(reversed, units.stress));
    }
  }
  chart.logarithmic = true;
  chart.xTitle = QCoreApplication::translate("SimulationFatigue", "Cycles");
  chart.yTitle = QCoreApplication::translate("SimulationFatigue", "Stress amplitude (%1)").arg(units.stress.name);
  chart.series = {specimen, part};
  return chart;
}

} // namespace mitcad::simulate
