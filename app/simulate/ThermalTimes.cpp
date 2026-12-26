// SPDX-License-Identifier: MIT
// Thermal studies over time (mitcad#6152): see ThermalTimes.hpp.
#include "ThermalTimes.hpp"

#include <algorithm>
#include <cmath>
#include <utility>
#include <vector>

#include <QCoreApplication>
#include <QJsonValue>
#include <QRegularExpression>

namespace mitcad::simulate {

namespace {

// The context of this file's words for the user.
struct Words {
  Q_DECLARE_TR_FUNCTIONS(ThermalTimes)
};

// A number as a field or a file has it, `decimalComma` with a comma for the
// decimal sign as well as a point.
std::optional<double> numberOf(QString text, bool decimalComma) {
  text = text.trimmed();
  if (decimalComma) {
    text.replace(QLatin1Char(','), QLatin1Char('.'));
  }
  bool ok = false;
  const double value = text.toDouble(&ok);
  return ok && std::isfinite(value) ? std::optional<double>(value) : std::nullopt;
}

double rowValue(const QJsonValue& row, int column) { return row.toArray().at(column).toDouble(); }

// The rows compared as numbers: a whole one may be kept as an integer.
bool sameRows(const QJsonArray& a, const QJsonArray& b) {
  if (a.size() != b.size()) {
    return false;
  }
  for (qsizetype i = 0; i < a.size(); ++i) {
    if (rowValue(a.at(i), 0) != rowValue(b.at(i), 0) || rowValue(a.at(i), 1) != rowValue(b.at(i), 1)) {
      return false;
    }
  }
  return true;
}

QString temperatureText(double celsius, const QuantityUnit& unit) {
  return legendValue(toShown(celsius, unit), unit.name);
}

} // namespace

QuantityUnit timeUnit(const QString& name) {
  if (name == QStringLiteral("min")) {
    return {QStringLiteral("min"), 60.0, 0.0};
  }
  if (name == QStringLiteral("h")) {
    return {QStringLiteral("h"), 3600.0, 0.0};
  }
  return {QStringLiteral("s"), 1.0, 0.0};
}

QuantityUnit timeUnitFor(double seconds) {
  return timeUnit(seconds >= 7200.0  ? QStringLiteral("h")
                  : seconds >= 120.0 ? QStringLiteral("min")
                                     : QStringLiteral("s"));
}

QString timeNumber(double seconds, const QuantityUnit& unit) {
  return QString::number(toShown(seconds, unit), 'g', 12);
}

QString timeText(double seconds, const QuantityUnit& unit) {
  const double shown = toShown(seconds, unit);
  return withUnit(shown < 1000.0 ? QString::number(shown, 'g', 4) : QString::number(shown, 'f', 0), unit.name);
}

TimeTable timeTableOf(const QString& text, const QuantityUnit& unit) {
  static const QRegularExpression gaps(QStringLiteral("[\\s,]+"));
  TimeTable table;
  for (const QString& pair : text.split(QLatin1Char(';'), Qt::SkipEmptyParts)) {
    if (pair.trimmed().isEmpty()) {
      continue;
    }
    const QStringList values = pair.trimmed().split(gaps, Qt::SkipEmptyParts);
    const std::optional<double> time = numberOf(values.value(0), false);
    const std::optional<double> factor = numberOf(values.value(1), false);
    if (values.size() != 2 || !time || !factor) {
      return {QJsonArray(), Words::tr("Type the table as pairs of a time and a factor separated by semicolons: 0 1; 10 0.")};
    }
    table.rows.append(QJsonArray{toModel(*time, unit), *factor});
  }
  if (table.rows.isEmpty()) {
    table.problem = Words::tr("Type the table as pairs of a time and a factor separated by semicolons: 0 1; 10 0.");
  }
  return table;
}

QString timeTableText(const QJsonArray& rows, const QuantityUnit& unit) {
  QStringList pairs;
  for (const QJsonValue& row : rows) {
    pairs << QStringLiteral("%1 %2").arg(timeNumber(rowValue(row, 0), unit),
                                         QString::number(rowValue(row, 1), 'g', 12));
  }
  return pairs.join(QStringLiteral("; "));
}

TimeTable timeTableOfCsv(const QString& csv, const QuantityUnit& unit) {
  QString text = csv;
  if (text.startsWith(QChar(0xFEFF))) {
    text.remove(0, 1); // a byte order mark
  }
  const QStringList lines = text.split(QRegularExpression(QStringLiteral("\\r\\n|\\r|\\n")));
  const QChar separator = text.contains(QLatin1Char('\t'))  ? QLatin1Char('\t')
                          : text.contains(QLatin1Char(';')) ? QLatin1Char(';')
                                                            : QLatin1Char(',');
  const bool decimalComma = separator != QLatin1Char(',');
  TimeTable table;
  bool first = true;
  for (qsizetype i = 0; i < lines.size(); ++i) {
    QString line = lines.at(i);
    if (line.trimmed().isEmpty()) {
      continue;
    }
    line.remove(QLatin1Char('"'));
    const QStringList cells = line.split(separator);
    const std::optional<double> time = numberOf(cells.value(0), decimalComma);
    const std::optional<double> factor = numberOf(cells.value(1), decimalComma);
    const bool heading = first;
    first = false;
    if (!time || !factor) {
      if (heading) {
        continue;
      }
      return {QJsonArray(), Words::tr("Line %1 of the file is not a time and a factor.").arg(i + 1)};
    }
    table.rows.append(QJsonArray{toModel(*time, unit), *factor});
  }
  if (table.rows.isEmpty()) {
    table.problem = Words::tr("The file has no lines with a time and a factor.");
  }
  return table;
}

QString timesNotImported(const QString& file, const QString& problem, const QuantityUnit& unit) {
  return Words::tr("Could not import %1. %2 The file needs a column of times (%3) and one of factors.")
      .arg(file, problem, unit.name);
}

QJsonArray switchRows(const TimeSwitch& times) {
  QJsonArray rows;
  if (times.on > 0.0) {
    rows.append(QJsonArray{0.0, 0.0});
    rows.append(QJsonArray{times.on, 0.0});
  }
  rows.append(QJsonArray{std::max(times.on, 0.0), 1.0});
  if (times.off) {
    rows.append(QJsonArray{*times.off, 1.0});
    rows.append(QJsonArray{*times.off, 0.0});
  }
  return rows;
}

std::optional<TimeSwitch> switchOf(const QJsonArray& rows) {
  TimeSwitch times;
  for (const QJsonValue& row : rows) {
    if (rowValue(row, 1) == 1.0) {
      times.on = rowValue(row, 0);
      break;
    }
  }
  const QJsonValue last = rows.isEmpty() ? QJsonValue() : rows.last();
  if (rows.size() > 1 && rowValue(last, 1) == 0.0) {
    times.off = rowValue(last, 0);
  }
  return sameRows(switchRows(times), rows) ? std::optional<TimeSwitch>(times) : std::nullopt;
}

double lastTime(const QJsonObject& overTime) {
  const QJsonArray times = overTime.value(QStringLiteral("times")).toArray();
  return times.isEmpty() ? 0.0 : times.last().toDouble();
}

QStringList overTimeLines(const QJsonObject& overTime, const QuantityUnit& temperature) {
  QStringList lines;
  if (overTime.isEmpty()) {
    return lines;
  }
  const double end = overTime.value(QStringLiteral("end")).toDouble();
  const QuantityUnit unit = timeUnitFor(end);
  const QJsonObject highest = overTime.value(QStringLiteral("highest")).toObject();
  const QJsonObject lowest = overTime.value(QStringLiteral("lowest")).toObject();
  const auto line = [&](const QString& text, const QJsonObject& extreme) {
    return text.arg(temperatureText(extreme.value(QStringLiteral("value")).toDouble(), temperature),
                    timeText(extreme.value(QStringLiteral("time")).toDouble(), unit));
  };
  lines << line(Words::tr("Highest of the whole time: %1 at %2"), highest);
  lines << line(Words::tr("Lowest of the whole time: %1 at %2"), lowest);
  lines << Words::tr("%n step(s) solved, %1 times kept", nullptr, overTime.value(QStringLiteral("steps")).toInt())
               .arg(overTime.value(QStringLiteral("times")).toArray().size());
  if (!overTime.value(QStringLiteral("completed")).toBool(true)) {
    lines << Words::tr("Canceled at %1 of %2. Solve calculates it again from the start.")
                 .arg(timeText(lastTime(overTime), unit), timeText(end, unit));
  }
  return lines;
}

QString overTimeLog(const QString& study, const QJsonObject& overTime) {
  return QStringLiteral("Simulation over time of %1: %2 steps, %3 times kept to %4 of %5 s, %6")
      .arg(study)
      .arg(overTime.value(QStringLiteral("steps")).toInt())
      .arg(overTime.value(QStringLiteral("times")).toArray().size())
      .arg(QString::number(lastTime(overTime), 'g', 6),
           QString::number(overTime.value(QStringLiteral("end")).toDouble(), 'g', 6),
           overTime.value(QStringLiteral("completed")).toBool(true) ? QStringLiteral("completed")
                                                                    : QStringLiteral("canceled"));
}

NoteChart probeCurves(const QJsonObject& overTime, const QuantityUnit& temperature, int most) {
  NoteChart chart;
  const QJsonArray times = overTime.value(QStringLiteral("times")).toArray();
  const QuantityUnit unit = timeUnitFor(overTime.value(QStringLiteral("end")).toDouble());
  for (const QJsonValue& value : overTime.value(QStringLiteral("probes")).toArray()) {
    const QJsonObject probe = value.toObject();
    const QJsonArray temperatures = probe.value(QStringLiteral("temperatures")).toArray();
    if (temperatures.isEmpty() || temperatures.size() != times.size() ||
        chart.series.size() >= static_cast<std::size_t>(std::max(most, 0))) {
      continue;
    }
    NoteChartSeries series;
    series.name = probe.value(QStringLiteral("name")).toString();
    series.points.reserve(static_cast<std::size_t>(times.size()));
    for (qsizetype i = 0; i < times.size(); ++i) {
      series.points.emplace_back(toShown(times.at(i).toDouble(), unit),
                                 toShown(temperatures.at(i).toDouble(), temperature));
    }
    chart.series.push_back(std::move(series));
  }
  if (!chart.series.empty()) {
    chart.xTitle = Words::tr("Time (%1)").arg(unit.name);
    chart.yTitle = Words::tr("Temperature (%1)").arg(temperature.name);
  }
  return chart;
}

NoteTable probeTable(const QJsonObject& overTime, const QuantityUnit& temperature) {
  NoteTable table;
  const QJsonArray times = overTime.value(QStringLiteral("times")).toArray();
  const QJsonArray probes = overTime.value(QStringLiteral("probes")).toArray();
  if (probes.isEmpty()) {
    return table;
  }
  const QuantityUnit unit = timeUnitFor(overTime.value(QStringLiteral("end")).toDouble());
  std::vector<QJsonArray> columns;
  for (const QJsonValue& probe : probes) {
    table.columns << probe.toObject().value(QStringLiteral("name")).toString();
    columns.push_back(probe.toObject().value(QStringLiteral("temperatures")).toArray());
  }
  for (qsizetype i = 0; i < times.size(); ++i) {
    NoteTable::Line line;
    line.name = timeText(times.at(i).toDouble(), unit);
    for (const QJsonArray& column : columns) {
      line.cells << (i < column.size() ? temperatureText(column.at(i).toDouble(), temperature)
                                       : QStringLiteral("–"));
    }
    table.lines.push_back(std::move(line));
  }
  return table;
}

void showTimesIn(ResultsMesh& mesh, const QuantityUnit& unit) {
  for (float& value : mesh.values) {
    value = static_cast<float>(toShown(value, unit));
  }
  for (ResultsProbe& probe : mesh.probes) {
    probe.value = toShown(probe.value, unit);
  }
  for (ResultsIso& iso : mesh.isoSurfaces) {
    iso.value = toShown(iso.value, unit);
  }
  mesh.min = toShown(mesh.min, unit);
  mesh.max = toShown(mesh.max, unit);
  mesh.unit = unit.name;
}

int timePictureAt(int tick) {
  const int cycle = kTimePictures + kLastPictureHeld;
  const int at = ((tick % cycle) + cycle) % cycle;
  return std::min(at, kTimePictures - 1);
}

double timeOfPicture(int picture, double last) {
  const int at = std::clamp(picture, 0, kTimePictures - 1);
  // The last one exactly the last time solved: the model refuses a later one.
  return at == kTimePictures - 1 ? last : last * at / (kTimePictures - 1);
}

} // namespace mitcad::simulate
