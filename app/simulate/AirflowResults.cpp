// SPDX-License-Identifier: MIT
// An airflow study in the app without a window (mitcad#6076): see
// AirflowResults.hpp.
#include "AirflowResults.hpp"

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <limits>
#include <utility>

#include <QCoreApplication>
#include <QLocale>

#include "FlowStudy.hpp"

namespace mitcad::simulate {
namespace {

// The most dots of a line (a slow eddy keeps the air for long).
constexpr int kMostDots = 200;
// The dots along a line of the middle duration.
constexpr double kDotsAlong = 12.0;
// The least time a picture of the moving dots stays (ms), how many times its
// own drawing it stays at least, the time in which the dots move a whole
// step (ms), and the most of a step they move at once.
constexpr qint64 kDotPicture = 40;
constexpr qint64 kDotRest = 3;
constexpr double kDotStepTime = 500.0;
constexpr double kDotMostAdvance = 0.25;
// Qt's plural forms take an int: a larger count of cells is said as more
// than this.
constexpr int kMostCounted = 2000000000;

std::vector<float> floatsOf(const QJsonValue& value) {
  const QJsonArray array = value.toArray();
  std::vector<float> out;
  out.reserve(static_cast<std::size_t>(array.size()));
  for (const QJsonValue& number : array) {
    out.push_back(static_cast<float>(number.toDouble()));
  }
  return out;
}

AirPoint add(const AirPoint& a, const AirPoint& b) { return {a[0] + b[0], a[1] + b[1], a[2] + b[2]}; }
AirPoint sub(const AirPoint& a, const AirPoint& b) { return {a[0] - b[0], a[1] - b[1], a[2] - b[2]}; }
AirPoint scaled(const AirPoint& a, double s) { return {a[0] * s, a[1] * s, a[2] * s}; }
double dot(const AirPoint& a, const AirPoint& b) { return a[0] * b[0] + a[1] * b[1] + a[2] * b[2]; }
AirPoint cross(const AirPoint& a, const AirPoint& b) {
  return {a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]};
}

// The point of the triangle nearest to `p`: inside it, on an edge or a
// corner, by which side of its edges the point lies on.
AirPoint nearestOnTriangle(const AirPoint& p, const AirPoint& a, const AirPoint& b, const AirPoint& c) {
  const AirPoint ab = sub(b, a);
  const AirPoint ac = sub(c, a);
  const AirPoint ap = sub(p, a);
  const double d1 = dot(ab, ap);
  const double d2 = dot(ac, ap);
  if (d1 <= 0.0 && d2 <= 0.0) {
    return a;
  }
  const AirPoint bp = sub(p, b);
  const double d3 = dot(ab, bp);
  const double d4 = dot(ac, bp);
  if (d3 >= 0.0 && d4 <= d3) {
    return b;
  }
  const double vc = d1 * d4 - d3 * d2;
  if (vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0) {
    return add(a, scaled(ab, d1 - d3 > 0.0 ? d1 / (d1 - d3) : 0.0));
  }
  const AirPoint cp = sub(p, c);
  const double d5 = dot(ab, cp);
  const double d6 = dot(ac, cp);
  if (d6 >= 0.0 && d5 <= d6) {
    return c;
  }
  const double vb = d5 * d2 - d1 * d6;
  if (vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0) {
    return add(a, scaled(ac, d2 - d6 > 0.0 ? d2 / (d2 - d6) : 0.0));
  }
  const double va = d3 * d6 - d5 * d4;
  if (va <= 0.0 && d4 - d3 >= 0.0 && d5 - d6 >= 0.0) {
    const double along = (d4 - d3) + (d5 - d6);
    return add(b, scaled(sub(c, b), along > 0.0 ? (d4 - d3) / along : 0.0));
  }
  const double sum = va + vb + vc;
  if (!(sum > 0.0)) {
    return a; // a triangle without an area
  }
  return add(a, add(scaled(ab, vb / sum), scaled(ac, vc / sum)));
}

} // namespace

// ---------------------------------------------------------------------------
// The lines, the vortices and the dots

std::vector<AirflowLine> airflowLines(const QJsonObject& answer) {
  std::vector<AirflowLine> lines;
  for (const QJsonValue& value : answer.value(QStringLiteral("lines")).toArray()) {
    const QJsonObject entry = value.toObject();
    AirflowLine line;
    line.points = floatsOf(entry.value(QStringLiteral("points")));
    line.speeds = floatsOf(entry.value(QStringLiteral("speeds")));
    line.times = floatsOf(entry.value(QStringLiteral("times")));
    if (line.speeds.size() < 2 || line.points.size() != 3 * line.speeds.size() ||
        line.times.size() != line.speeds.size()) {
      continue;
    }
    lines.push_back(std::move(line));
  }
  return lines;
}

std::vector<FlowLine> airflowSceneLines(const std::vector<AirflowLine>& lines, const QuantityUnit* speed) {
  std::vector<FlowLine> out;
  out.reserve(lines.size());
  for (const AirflowLine& line : lines) {
    FlowLine drawn;
    drawn.points.reserve(line.speeds.size());
    for (std::size_t i = 0; i + 2 < line.points.size(); i += 3) {
      drawn.points.push_back({static_cast<double>(line.points[i]), static_cast<double>(line.points[i + 1]),
                              static_cast<double>(line.points[i + 2])});
    }
    if (speed != nullptr) {
      drawn.values.reserve(line.speeds.size());
      for (const float value : line.speeds) {
        drawn.values.push_back(toShown(static_cast<double>(value), *speed));
      }
    }
    out.push_back(std::move(drawn));
  }
  return out;
}

AirflowVortices airflowVortices(const QJsonObject& answer) {
  AirflowVortices vortices;
  vortices.points = floatsOf(answer.value(QStringLiteral("points")));
  vortices.values = floatsOf(answer.value(QStringLiteral("values")));
  const QJsonArray triangles = answer.value(QStringLiteral("triangles")).toArray();
  if (vortices.points.size() != 3 * vortices.values.size() || triangles.size() % 3 != 0) {
    return AirflowVortices();
  }
  const int points = static_cast<int>(vortices.values.size());
  vortices.triangles.reserve(static_cast<std::size_t>(triangles.size()));
  for (const QJsonValue& index : triangles) {
    const int k = index.toInt(-1);
    if (k < 0 || k >= points) {
      return AirflowVortices();
    }
    vortices.triangles.push_back(k);
  }
  return vortices;
}

std::optional<AirflowRange> airflowSpeeds(const std::vector<AirflowLine>& lines, const std::vector<float>& more) {
  AirflowRange range{std::numeric_limits<double>::infinity(), -std::numeric_limits<double>::infinity()};
  const auto take = [&range](const std::vector<float>& values) {
    for (const float value : values) {
      if (std::isfinite(value)) {
        range.low = std::min(range.low, static_cast<double>(value));
        range.high = std::max(range.high, static_cast<double>(value));
      }
    }
  };
  for (const AirflowLine& line : lines) {
    take(line.speeds);
  }
  take(more);
  if (range.low > range.high) {
    return std::nullopt;
  }
  return range;
}

QString AirflowPicture::log(const QString& study) const {
  return QStringLiteral("Simulation airflow picture: %1 %2 lines, %3 vortex triangles%4")
      .arg(study)
      .arg(static_cast<int>(lines.size()))
      .arg(vortices.count())
      .arg(animate ? QStringLiteral(", moving") : QString());
}

double airflowDotStep(const std::vector<AirflowLine>& lines) {
  std::vector<float> durations;
  durations.reserve(lines.size());
  for (const AirflowLine& line : lines) {
    if (!line.times.empty() && std::isfinite(line.times.back()) && line.times.back() > 0.0f) {
      durations.push_back(line.times.back());
    }
  }
  if (durations.empty()) {
    return 0.0;
  }
  const auto middle = durations.begin() + static_cast<std::ptrdiff_t>(durations.size() / 2);
  std::nth_element(durations.begin(), middle, durations.end());
  return static_cast<double>(*middle) / kDotsAlong;
}

std::vector<float> airflowDots(const std::vector<AirflowLine>& lines, double step, double phase) {
  std::vector<float> dots;
  if (!(step > 0.0) || !std::isfinite(step) || !std::isfinite(phase)) {
    return dots;
  }
  const double share = phase - std::floor(phase);
  for (const AirflowLine& line : lines) {
    std::size_t segment = 0;
    for (int k = 0; k < kMostDots; ++k) {
      const double time = (static_cast<double>(k) + share) * step;
      while (segment + 1 < line.times.size() && static_cast<double>(line.times[segment + 1]) < time) {
        ++segment;
      }
      if (segment + 1 >= line.times.size()) {
        break; // past the line's end
      }
      const double from = static_cast<double>(line.times[segment]);
      const double to = static_cast<double>(line.times[segment + 1]);
      const double at = to > from ? std::clamp((time - from) / (to - from), 0.0, 1.0) : 0.0;
      for (std::size_t axis = 0; axis < 3; ++axis) {
        const double a = static_cast<double>(line.points[3 * segment + axis]);
        const double b = static_cast<double>(line.points[3 * segment + 3 + axis]);
        dots.push_back(static_cast<float>(a + (b - a) * at));
      }
    }
  }
  return dots;
}

qint64 airflowDotPause(qint64 drawnMs) { return std::max(kDotPicture, kDotRest * drawnMs); }

double airflowDotAdvance(qint64 sinceMs) {
  return std::clamp(static_cast<double>(sinceMs) / kDotStepTime, 0.0, kDotMostAdvance);
}

// ---------------------------------------------------------------------------
// The wind's direction and the probes

QString windAxis(const QJsonArray& direction) {
  const std::optional<AirPoint> unit = windUnit(direction);
  if (!unit) {
    return QString();
  }
  const char* const names[] = {"x", "y", "z"};
  for (std::size_t k = 0; k < 3; ++k) {
    if (std::abs(std::abs((*unit)[k]) - 1.0) < 1e-12) {
      return ((*unit)[k] < 0.0 ? QStringLiteral("-") : QString()) + QString::fromLatin1(names[k]);
    }
  }
  return QString();
}

QJsonArray windVector(const QString& axis) {
  const double sign = axis.startsWith(QLatin1Char('-')) ? -1.0 : 1.0;
  const QChar name = axis.isEmpty() ? QChar() : axis.back();
  return {name == QLatin1Char('x') ? sign : 0.0, name == QLatin1Char('y') ? sign : 0.0,
          name == QLatin1Char('z') ? sign : 0.0};
}

std::optional<AirPoint> windUnit(const QJsonArray& direction) {
  if (direction.size() != 3) {
    return std::nullopt;
  }
  const AirPoint v{direction.at(0).toDouble(), direction.at(1).toDouble(), direction.at(2).toDouble()};
  const double length = std::sqrt(dot(v, v));
  if (!std::isfinite(length) || !(length > 1e-12)) {
    return std::nullopt;
  }
  return scaled(v, 1.0 / length);
}

std::optional<WindArrow> windArrow(const QJsonArray& direction, const AirPoint& low, const AirPoint& high) {
  const std::optional<AirPoint> unit = windUnit(direction);
  const AirPoint size = sub(high, low);
  const double diagonal = std::sqrt(dot(size, size));
  if (!unit || !std::isfinite(diagonal) || !(diagonal > 0.0)) {
    return std::nullopt;
  }
  WindArrow arrow;
  arrow.direction = *unit;
  arrow.length = diagonal / 3.0;
  double reach = 0.0; // from the box's middle to its side facing the wind
  for (std::size_t k = 0; k < 3; ++k) {
    reach += 0.5 * std::abs((*unit)[k]) * size[k];
  }
  const AirPoint middle = scaled(add(low, high), 0.5);
  arrow.tip = sub(middle, scaled(*unit, reach + 0.5 * arrow.length));
  return arrow;
}

AirPoint probeOffSurface(const AirPoint& at, double distance, const std::vector<float>& points,
                         const std::vector<int>& triangles, int count) {
  double best = std::numeric_limits<double>::infinity();
  AirPoint normal{};
  const auto corner = [&points](int index) {
    const std::size_t k = static_cast<std::size_t>(index) * 3;
    return AirPoint{static_cast<double>(points[k]), static_cast<double>(points[k + 1]),
                    static_cast<double>(points[k + 2])};
  };
  const std::size_t end = std::min(triangles.size() / 3, static_cast<std::size_t>(std::max(count, 0)));
  for (std::size_t t = 0; t < end; ++t) {
    const int ia = triangles[3 * t];
    const int ib = triangles[3 * t + 1];
    const int ic = triangles[3 * t + 2];
    const int last = static_cast<int>(points.size() / 3);
    if (std::min({ia, ib, ic}) < 0 || std::max({ia, ib, ic}) >= last) {
      continue;
    }
    const AirPoint a = corner(ia);
    const AirPoint b = corner(ib);
    const AirPoint c = corner(ic);
    const AirPoint across = cross(sub(b, a), sub(c, a));
    const double area = std::sqrt(dot(across, across));
    if (!(area > 0.0)) {
      continue;
    }
    const AirPoint off = sub(at, nearestOnTriangle(at, a, b, c));
    const double away = dot(off, off);
    if (away < best) {
      best = away;
      normal = scaled(across, 1.0 / area);
    }
  }
  return add(at, scaled(normal, distance));
}

// ---------------------------------------------------------------------------
// Words

QString memoryText(double bytes) {
  const QLocale locale;
  if (bytes >= 1e9) {
    return withUnit(locale.toString(bytes / 1e9, 'f', bytes < 1e10 ? 1 : 0),
                    QCoreApplication::translate("AirflowStudy", "GB"));
  }
  return withUnit(locale.toString(std::max(1.0, std::round(bytes / 1e7) * 10.0), 'f', 0),
                  QCoreApplication::translate("AirflowStudy", "MB"));
}

double cellsShown(double cells) {
  const double step = cells >= 1e7 ? 1e6 : cells >= 1e6 ? 1e5 : cells >= 1e4 ? 1e3 : 1.0;
  return std::round(cells / step) * step;
}

QString flowCaption(const QJsonObject& flow, const Units& units) {
  const QuantityUnit unit = flowUnit(QStringLiteral("m/s"), units, QStringLiteral("airflow"));
  const double speed = toShown(flow.value(QStringLiteral("speed")).toDouble(10.0), unit);
  // Three digits, or every digit before the decimal point: "10", "0.25",
  // "1458".
  const QString number = std::abs(speed) < 999.5 ? QString::number(speed, 'g', 3) : QString::number(speed, 'f', 0);
  const QString shown = withUnit(number, unit.name);
  const QJsonValue fluid = flow.value(QStringLiteral("fluid"));
  if (fluid.isObject()) {
    //: Beside the arrow of a fluid given by its density and viscosity; %1 its speed with its unit ("2 m/s").
    return QCoreApplication::translate("AirflowStudy", "Flow %1").arg(shown);
  }
  if (fluid.toString() == QStringLiteral("water")) {
    //: Beside the arrow of the water flowing in; %1 its speed with its unit ("2 m/s").
    return QCoreApplication::translate("AirflowStudy", "Water %1").arg(shown);
  }
  //: Beside the arrow of the air flowing in; %1 its speed with its unit ("10 m/s").
  return QCoreApplication::translate("AirflowStudy", "Air %1").arg(shown);
}

QStringList airflowEstimateLines(const QJsonObject& estimate, const Units& units) {
  if (!estimate.value(QStringLiteral("cells")).isDouble()) {
    return QStringList();
  }
  const QuantityUnit& length = units.length;
  QStringList lines;
  const double cells = cellsShown(estimate.value(QStringLiteral("cells")).toDouble());
  const QString size =
      legendValue(toShown(estimate.value(QStringLiteral("cell_size")).toDouble(), length), length.name);
  const QString memory = memoryText(estimate.value(QStringLiteral("memory")).toDouble());
  if (cells > static_cast<double>(kMostCounted)) {
    //: %Ln the cells the fluid is divided into, %1 a cell's size and %2 the memory, both with their unit ("0.31 mm").
    lines << QCoreApplication::translate("AirflowStudy", "More than %Ln cell(s) of %1, %2 of memory", nullptr,
                                         kMostCounted)
                 .arg(size, memory);
  } else {
    //: %Ln the cells the fluid is divided into, %1 a cell's size and %2 the memory, both with their unit ("0.31 mm").
    lines << QCoreApplication::translate("AirflowStudy", "%Ln cell(s) of %1, %2 of memory", nullptr,
                                         static_cast<int>(cells))
                 .arg(size, memory);
  }
  const QString device = estimate.value(QStringLiteral("device")).toString();
  const QJsonValue seconds = estimate.value(QStringLiteral("seconds"));
  if (!seconds.isDouble()) {
    lines << QCoreApplication::translate("AirflowStudy", "Solved on %1; the time is known after the first solve")
                 .arg(device);
  } else if (seconds.toDouble() < 1.0) {
    // durationText has words here, not a value with its unit.
    //: %1 the processor or the graphics card.
    lines << QCoreApplication::translate("AirflowStudy", "Less than a second on %1").arg(device);
  } else {
    //: %1 a time with its unit ("5 min"), %2 the processor or the graphics card.
    lines << QCoreApplication::translate("AirflowStudy", "At most %1 on %2")
                 .arg(durationText(seconds.toDouble()), device);
  }
  return lines;
}

QString airflowSolvingText(const QString& study, const QJsonObject& progress, const Units& units) {
  const QJsonValue travel = progress.value(QStringLiteral("travel"));
  if (!travel.isDouble()) {
    return QString();
  }
  const int lengths = qRound(travel.toDouble());
  const QJsonValue drag = progress.value(QStringLiteral("drag"));
  const QJsonValue left = progress.value(QStringLiteral("seconds_left"));
  // Under a second durationText has words, not a value with its unit: a
  // sentence of its own.
  const bool ending = left.isDouble() && left.toDouble() < 1.0;
  const QString time = left.isDouble() && !ending ? durationText(left.toDouble()) : QString();
  if (!drag.isDouble()) {
    if (ending) {
      //: %1 the study, %Ln how many times the body's own length the flow has gone.
      return QCoreApplication::translate(
                 "AirflowStudy",
                 "Solving %1: the flow has traveled %Ln body length(s), less than a second left", nullptr, lengths)
          .arg(study);
    }
    if (time.isEmpty()) {
      //: %1 the study, %Ln how many times the body's own length the flow has gone.
      return QCoreApplication::translate("AirflowStudy", "Solving %1: the flow has traveled %Ln body length(s)",
                                         nullptr, lengths)
          .arg(study);
    }
    //: %1 the study, %Ln how many times the body's own length the flow has gone, %2 a time with its unit ("3 min").
    return QCoreApplication::translate(
               "AirflowStudy", "Solving %1: the flow has traveled %Ln body length(s), at most %2 left", nullptr,
               lengths)
        .arg(study, time);
  }
  const QString force = flowText(QStringLiteral("drag"), drag.toDouble(), QStringLiteral("N"), units);
  if (ending) {
    //: %1 the study, %Ln how many times the body's own length the flow has gone, %2 the drag with its unit ("0.42 N").
    return QCoreApplication::translate(
               "AirflowStudy",
               "Solving %1: the flow has traveled %Ln body length(s), drag %2, less than a second left", nullptr,
               lengths)
        .arg(study, force);
  }
  if (time.isEmpty()) {
    //: %1 the study, %Ln how many times the body's own length the flow has gone, %2 the drag with its unit ("0.42 N").
    return QCoreApplication::translate("AirflowStudy",
                                       "Solving %1: the flow has traveled %Ln body length(s), drag %2", nullptr,
                                       lengths)
        .arg(study, force);
  }
  //: %1 the study, %Ln how many times the body's own length the flow has gone, %2 the drag with its unit ("0.42 N"),
  //: %3 a time with its unit ("3 min").
  return QCoreApplication::translate(
             "AirflowStudy", "Solving %1: the flow has traveled %Ln body length(s), drag %2, at most %3 left", nullptr,
             lengths)
      .arg(study, force, time);
}

QString airflowEndText(const QJsonObject& airflow) {
  const QString ended = airflow.value(QStringLiteral("ended")).toString();
  if (ended == QStringLiteral("running")) {
    return QCoreApplication::translate("AirflowStudy", "The flow so far: the study is still being solved.");
  }
  if (ended == QStringLiteral("stopped")) {
    return QCoreApplication::translate(
        "AirflowStudy", "The solve was stopped before the drag settled: the numbers are those of the flow so far.");
  }
  const QJsonValue spread = airflow.value(QStringLiteral("spread"));
  const QString percent =
      spread.isDouble() ? withUnit(QLocale().toString(100.0 * spread.toDouble(), 'f', 1), QStringLiteral("%"))
                        : QString();
  if (airflow.value(QStringLiteral("settled")).toBool()) {
    return percent.isEmpty()
               ? QCoreApplication::translate("AirflowStudy", "The drag settled.")
               : QCoreApplication::translate("AirflowStudy", "The drag settled: its last averages differ by %1.")
                     .arg(percent);
  }
  return percent.isEmpty()
             ? QCoreApplication::translate("AirflowStudy", "The drag had not settled when the solve ended.")
             : QCoreApplication::translate(
                   "AirflowStudy", "The drag had not settled when the solve ended: its last averages differ by %1.")
                   .arg(percent);
}

QString airflowLog(const QString& study, const QJsonObject& airflow) {
  return QStringLiteral("Simulation airflow of %1: %2, drag %3 N, %4, %5 cells on %6")
      .arg(study, airflow.value(QStringLiteral("ended")).toString(),
           QString::number(airflow.value(QStringLiteral("drag")).toDouble(), 'g', 4),
           airflow.value(QStringLiteral("checked")).toBool() ? QStringLiteral("checked") : QStringLiteral("not checked"),
           QString::number(airflow.value(QStringLiteral("cells")).toDouble(), 'f', 0),
           airflow.value(QStringLiteral("device")).toString());
}

QString airProbeText(const QString& name, const QJsonObject& probe, const QuantityUnit& speed,
                     const QuantityUnit& pressure) {
  const QJsonValue air = probe.value(QStringLiteral("air_speed"));
  if (!air.isDouble()) {
    return QCoreApplication::translate("AirflowStudy", "%1: in a body or outside the flow solved").arg(name);
  }
  return QStringLiteral("%1: %2, %3")
      .arg(name, legendValue(toShown(air.toDouble(), speed), speed.name),
           legendValue(toShown(probe.value(QStringLiteral("pressure")).toDouble(), pressure), pressure.name));
}

} // namespace mitcad::simulate
