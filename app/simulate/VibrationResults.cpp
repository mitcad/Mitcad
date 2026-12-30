// SPDX-License-Identifier: MIT
// A vibration study's answers in words, tables and charts (mitcad#6852): see
// VibrationResults.hpp.
#include "VibrationResults.hpp"

#include <algorithm>
#include <cmath>
#include <vector>

#include <QCoreApplication>
#include <QPointF>
#include <QStringList>

namespace mitcad::simulate {
namespace {

QString dash() { return QString(QChar(0x2013)); }

QString inUnit(const QJsonValue& value, const QuantityUnit& unit) {
  return value.isDouble() ? legendValue(toShown(value.toDouble(), unit), unit.name) : dash();
}

QString gravities(const QJsonValue& value) {
  return value.isDouble() ? legendValue(value.toDouble(), QStringLiteral("g")) : dash();
}

QString hertz(const QJsonValue& value) { return value.isDouble() ? frequencyText(value.toDouble()) : dash(); }

void addLine(NoteTable& table, const QString& name, const QStringList& cells) {
  NoteTable::Line line;
  line.name = name;
  line.cells = cells;
  table.lines.push_back(line);
}

QString stressName() { return QCoreApplication::translate("SimulationVibration", "Von Mises stress"); }
QString displacementName() { return QCoreApplication::translate("SimulationVibration", "Displacement"); }
QString accelerationName() { return QCoreApplication::translate("SimulationVibration", "Acceleration"); }
QString frequencyName() { return QCoreApplication::translate("SimulationVibration", "Frequency"); }

// A quantity's name, unit and size in the model's unit, for a chart.
struct ChartQuantity {
  QString title;
  double size = 1.0;
};

ChartQuantity chartQuantity(const QString& quantity, const Units& units) {
  const auto title = [](const QString& name, const QString& unit) {
    return QCoreApplication::translate("SimulationVibration", "%1 (%2)").arg(name, unit);
  };
  if (quantity == QLatin1String("stress")) {
    return {title(stressName(), units.stress.name), units.stress.size};
  }
  if (quantity == QLatin1String("displacement")) {
    return {title(displacementName(), units.length.name), units.length.size};
  }
  if (quantity == QLatin1String("displacement_density")) {
    return {title(QCoreApplication::translate("SimulationVibration", "Displacement density"),
                  units.length.name + QString::fromUtf8("²/Hz")),
            units.length.size * units.length.size};
  }
  if (quantity == QLatin1String("acceleration_density")) {
    return {title(QCoreApplication::translate("SimulationVibration", "Acceleration density"),
                  QString::fromUtf8("g²/Hz")),
            1.0};
  }
  return {title(accelerationName(), QStringLiteral("g")), 1.0};
}

} // namespace

QString frequencyText(double frequency) { return legendValue(frequency, QStringLiteral("Hz")); }

QString modeText(const QJsonValue& mode) {
  return mode.isDouble() ? QCoreApplication::translate("SimulationVibration", "Mode %1").arg(mode.toInt()) : QString();
}

QVector<QPair<QString, QString>> peakChoices(const QJsonArray& peaks) {
  QVector<QPair<QString, QString>> choices;
  for (int i = 0; i < peaks.size(); ++i) {
    const QJsonObject peak = peaks.at(i).toObject();
    const QString mode = modeText(peak.value(QStringLiteral("mode")));
    const QString frequency = hertz(peak.value(QStringLiteral("frequency")));
    choices.append(qMakePair(QString::number(i),
                             mode.isEmpty()
                                 ? frequency
                                 //: %1 the mode ("Mode 1"), %2 its frequency with its unit ("209 Hz").
                                 : QCoreApplication::translate("SimulationVibration", "%1: %2").arg(mode, frequency)));
  }
  return choices;
}

NoteTable vibrationNumbers(const QJsonObject& vibration, const Units& units) {
  NoteTable table;
  if (vibration.isEmpty()) {
    return table;
  }
  if (vibration.value(QStringLiteral("rms")).isObject()) {
    table.columns << QCoreApplication::translate("SimulationVibration", "RMS")
                  << QCoreApplication::translate("SimulationVibration", "Three Times the RMS");
    const QJsonObject rms = vibration.value(QStringLiteral("rms")).toObject();
    const QJsonObject most = vibration.value(QStringLiteral("three_sigma")).toObject();
    const auto value = [](const QJsonObject& of, const char* key) {
      return of.value(QLatin1String(key)).toObject().value(QStringLiteral("value"));
    };
    addLine(table, stressName(),
            {inUnit(value(rms, "stress"), units.stress), inUnit(value(most, "stress"), units.stress)});
    addLine(table, displacementName(),
            {inUnit(value(rms, "displacement"), units.length), inUnit(value(most, "displacement"), units.length)});
    addLine(table, accelerationName(),
            {gravities(value(rms, "acceleration")), gravities(value(most, "acceleration"))});
    return table;
  }
  table.columns << QCoreApplication::translate("SimulationVibration", "Largest") << frequencyName()
                << QCoreApplication::translate("SimulationVibration", "Mode")
                << QCoreApplication::translate("SimulationVibration", "Body");
  const auto add = [&table, &vibration](const char* key, const QString& name, const auto& text) {
    const QJsonObject own = vibration.value(QLatin1String(key)).toObject();
    const QString mode = modeText(own.value(QStringLiteral("mode")));
    addLine(table, name,
            {text(own.value(QStringLiteral("value"))), hertz(own.value(QStringLiteral("frequency"))),
             mode.isEmpty() ? dash() : mode, own.value(QStringLiteral("body")).toString()});
  };
  add("largest_stress", stressName(), [&units](const QJsonValue& value) { return inUnit(value, units.stress); });
  add("largest_displacement", displacementName(),
      [&units](const QJsonValue& value) { return inUnit(value, units.length); });
  add("largest_acceleration", accelerationName(), [](const QJsonValue& value) { return gravities(value); });
  return table;
}

NoteTable vibrationBodies(const QJsonObject& vibration, const Units& units) {
  NoteTable table;
  const QJsonArray bodies = vibration.value(QStringLiteral("bodies")).toArray();
  if (bodies.size() < 2) {
    return table;
  }
  const bool random = vibration.value(QStringLiteral("rms")).isObject();
  table.columns << (random ? QCoreApplication::translate("SimulationVibration", "Three Times the RMS Stress")
                           : QCoreApplication::translate("SimulationVibration", "Largest Stress"));
  if (!random) {
    table.columns << frequencyName();
  }
  table.columns << QCoreApplication::translate("SimulationVibration", "Safety Factor");
  for (const QJsonValue& value : bodies) {
    const QJsonObject body = value.toObject();
    QStringList cells{inUnit(body.value(QStringLiteral("stress")), units.stress)};
    if (!random) {
      cells << hertz(body.value(QStringLiteral("frequency")));
    }
    const QJsonValue safety = body.value(QStringLiteral("safety_factor"));
    cells << (safety.isDouble() ? legendValue(safety.toDouble(), QString()) : dash());
    addLine(table, body.value(QStringLiteral("name")).toString(), cells);
  }
  return table;
}

NoteTable peakTable(const QJsonArray& peaks, const Units& units) {
  NoteTable table;
  if (peaks.isEmpty()) {
    return table;
  }
  const bool stresses = std::any_of(peaks.begin(), peaks.end(), [](const QJsonValue& peak) {
    return peak.toObject().value(QStringLiteral("stress")).isDouble();
  });
  table.columns << frequencyName();
  if (stresses) {
    table.columns << QCoreApplication::translate("SimulationVibration", "Stress");
  }
  table.columns << displacementName() << accelerationName();
  for (const QJsonValue& value : peaks) {
    const QJsonObject peak = value.toObject();
    const QString mode = modeText(peak.value(QStringLiteral("mode")));
    QStringList cells{hertz(peak.value(QStringLiteral("frequency")))};
    if (stresses) {
      cells << inUnit(peak.value(QStringLiteral("stress")), units.stress);
    }
    cells << inUnit(peak.value(QStringLiteral("displacement")), units.length)
          << gravities(peak.value(QStringLiteral("acceleration")));
    addLine(table, mode.isEmpty() ? QCoreApplication::translate("SimulationVibration", "No mode") : mode, cells);
  }
  return table;
}

NoteChart responseChart(const QJsonObject& curve, const QString& quantity, const QJsonArray& peaks,
                        const Units& units) {
  NoteChart chart;
  const QJsonArray frequencies = curve.value(QStringLiteral("frequency")).toArray();
  const QJsonArray values = curve.value(quantity).toArray();
  const ChartQuantity shown = chartQuantity(quantity, units);
  NoteChartSeries series;
  for (qsizetype i = 0; i < std::min(frequencies.size(), values.size()); ++i) {
    const double frequency = frequencies.at(i).toDouble();
    const double value = values.at(i).toDouble() / shown.size;
    // The axes are in powers of ten: a point that does not move has no place.
    if (frequency > 0.0 && value > 0.0 && std::isfinite(value)) {
      series.points.emplace_back(frequency, value);
    }
  }
  if (series.points.empty()) {
    return chart;
  }
  for (const QJsonValue& entry : peaks) {
    const QJsonObject peak = entry.toObject();
    const double frequency = peak.value(QStringLiteral("frequency")).toDouble();
    const double value = peak.value(quantity).toDouble() / shown.size;
    if (frequency > 0.0 && value > 0.0) {
      series.marks.emplace_back(frequency, value);
      series.markNames << modeText(peak.value(QStringLiteral("mode")));
    }
  }
  chart.logarithmic = true;
  chart.xTitle = QCoreApplication::translate("SimulationVibration", "Frequency (Hz)");
  chart.yTitle = shown.title;
  chart.series = {series};
  return chart;
}

NoteTable usualDamping(const QJsonArray& materials) {
  // As core/model's simulation::vibration::USUAL_DAMPING and the user
  // guide's table.
  const auto range = [](const QString& low, const QString& high) {
    return QCoreApplication::translate("SimulationVibration", "%1 to %2").arg(low, withUnit(high, QStringLiteral("%")));
  };
  NoteTable table;
  addLine(table, QCoreApplication::translate("SimulationVibration", "One piece of metal"),
          {range(QStringLiteral("0.2"), QStringLiteral("1"))});
  addLine(table, QCoreApplication::translate("SimulationVibration", "Bolted or riveted metal"),
          {range(QStringLiteral("2"), QStringLiteral("5"))});
  addLine(table, QCoreApplication::translate("SimulationVibration", "Printed or molded plastic"),
          {range(QStringLiteral("1"), QStringLiteral("4"))});
  QStringList shown;
  for (const QJsonValue& value : materials) {
    const QJsonObject material = value.toObject();
    const QString id = material.value(QStringLiteral("material")).toString();
    const double loss = material.value(QStringLiteral("loss_factor")).toDouble();
    if (!(loss > 0.0) || shown.contains(id)) {
      continue;
    }
    shown << id;
    addLine(table,
            QCoreApplication::translate("SimulationVibration", "%1, the bare material")
                .arg(material.value(QStringLiteral("material_name")).toString()),
            {legendValue(50.0 * loss, QStringLiteral("%"))});
  }
  return table;
}

bool shakesAtRandom(const QJsonObject& vibration) {
  return vibration.value(QStringLiteral("shaking")).toObject().value(QStringLiteral("type")).toString() ==
         QLatin1String("random");
}

} // namespace mitcad::simulate
