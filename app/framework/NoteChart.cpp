// SPDX-License-Identifier: MIT
// A line chart in a panel's note row (mitcad#3354): see NoteChart.hpp.
#include "NoteChart.hpp"

#include <algorithm>
#include <cmath>
#include <limits>

#include <QStringList>

namespace mitcad {

bool sameChartPoints(const std::vector<QPointF>& a, const std::vector<QPointF>& b) {
  const auto same = [](double p, double q) { return p == q || (std::isnan(p) && std::isnan(q)); };
  return std::equal(a.begin(), a.end(), b.begin(), b.end(), [&same](const QPointF& p, const QPointF& q) {
    return same(p.x(), q.x()) && same(p.y(), q.y());
  });
}

std::vector<double> chartTicks(double low, double high, int most) {
  most = std::max(2, most);
  if (!std::isfinite(low) || !std::isfinite(high) || high < low) {
    return {0.0, 1.0};
  }
  if (high - low <= 0.0) {
    if (low == 0.0) {
      return {0.0, 1.0};
    }
    // One value: from zero to it.
    return low > 0.0 ? chartTicks(0.0, low, most) : chartTicks(low, 0.0, most);
  }
  const double raw = (high - low) / static_cast<double>(most - 1);
  const double magnitude = std::pow(10.0, std::floor(std::log10(raw)));
  double step = magnitude;
  double first = 0.0;
  long count = 0;
  for (const double multiple : {1.0, 2.0, 5.0, 10.0, 20.0}) {
    step = multiple * magnitude;
    first = std::floor(low / step + 1e-9) * step;
    const double last = std::ceil(high / step - 1e-9) * step;
    count = std::lround((last - first) / step) + 1;
    if (count <= most) {
      break;
    }
  }
  std::vector<double> ticks;
  ticks.reserve(static_cast<size_t>(std::max(2L, count)));
  for (long i = 0; i < std::max(2L, count); ++i) {
    double value = first + static_cast<double>(i) * step;
    if (std::abs(value) < step * 1e-9) {
      value = 0.0; // no "-0"
    }
    ticks.push_back(value);
  }
  return ticks;
}

QString chartTickText(double value, double step) {
  if (std::abs(value) < std::abs(step) * 1e-9) {
    value = 0.0;
  }
  // The decimals the step needs: 0.25 two, 0.5 one, 20 none.
  int decimals = 0;
  const double size = std::abs(step);
  while (decimals < 9 && size > 0.0) {
    const double scaled = size * std::pow(10.0, decimals);
    if (std::abs(scaled - std::round(scaled)) < 1e-6 * std::max(1.0, scaled)) {
      break;
    }
    ++decimals;
  }
  return QString::number(value, 'f', decimals);
}

std::vector<double> chartLogTicks(double low, double high, int most) {
  most = std::max(2, most);
  if (!std::isfinite(low) || !std::isfinite(high) || low <= 0.0 || high < low) {
    return {1.0, 10.0};
  }
  const int first = static_cast<int>(std::floor(std::log10(low) + 1e-9));
  const int last = std::max(first + 1, static_cast<int>(std::ceil(std::log10(high) - 1e-9)));
  // 1, 2 and 5 of each power from the one at or below `low` to the one at or
  // above `high`.
  std::vector<double> fine;
  for (int power = first; power <= last; ++power) {
    for (const double multiple : {1.0, 2.0, 5.0}) {
      const double tick = multiple * std::pow(10.0, power);
      if (tick <= low * (1.0 + 1e-9)) {
        fine.assign(1, tick);
      } else if (fine.empty() || fine.back() < high * (1.0 - 1e-9)) {
        fine.push_back(tick);
      }
    }
  }
  if (fine.size() >= 2 && fine.size() <= static_cast<std::size_t>(most)) {
    return fine;
  }
  const int step = std::max(1, (last - first + most - 2) / (most - 1));
  std::vector<double> ticks;
  for (int power = first; power < last + step; power += step) {
    ticks.push_back(std::pow(10.0, power));
  }
  return ticks;
}

QString chartLogTickText(double value) {
  if (!(value >= 999.999999)) {
    return QString::number(value, 'g', 3);
  }
  const int power = static_cast<int>(std::floor(std::log10(value) + 1e-9));
  const QString digits = QString::fromUtf8("⁰¹²³⁴⁵⁶⁷⁸⁹");
  QString raised;
  for (const QChar digit : QString::number(power)) {
    raised += digits.at(digit.digitValue());
  }
  const double multiple = std::round(value / std::pow(10.0, power));
  const QString ten = QStringLiteral("10") + raised;
  return multiple == 1.0 ? ten : QString::fromUtf8("%1·%2").arg(QString::number(multiple, 'f', 0), ten);
}

std::vector<double> chartFrequencyTicks(double low, double high) {
  if (!std::isfinite(low) || !std::isfinite(high) || low <= 0.0 || high < low) {
    return {20.0, 20000.0};
  }
  std::vector<double> ticks;
  const int first = static_cast<int>(std::floor(std::log10(low) + 1e-9));
  for (int power = first; power <= first + 12; ++power) {
    for (const double multiple : {1.0, 2.0, 5.0}) {
      const double tick = multiple * std::pow(10.0, power);
      if (tick <= low * (1.0 + 1e-3)) {
        ticks.assign(1, tick);
      } else {
        ticks.push_back(tick);
        if (tick >= high * (1.0 - 1e-3)) {
          return ticks;
        }
      }
    }
  }
  return ticks;
}

QString chartFrequencyText(double value) {
  return value >= 999.999 ? QStringLiteral("%1k").arg(QString::number(value / 1000.0, 'g', 3))
                          : QString::number(value, 'g', 3);
}

QColor NoteChartMap::color(double value, bool dark) const {
  const std::vector<QColor>& stops = dark && !darkColors.empty() ? darkColors : colors;
  if (!std::isfinite(value) || stops.empty()) {
    return QColor();
  }
  if (stops.size() == 1 || !(high > low)) {
    return stops.front();
  }
  const double along = std::clamp((value - low) / (high - low), 0.0, 1.0) * static_cast<double>(stops.size() - 1);
  const std::size_t before = std::min(static_cast<std::size_t>(along), stops.size() - 2);
  const double share = along - static_cast<double>(before);
  const auto mix = [share](int a, int b) { return static_cast<int>(std::lround(a + (b - a) * share)); };
  const QColor& a = stops[before];
  const QColor& b = stops[before + 1];
  return QColor(mix(a.red(), b.red()), mix(a.green(), b.green()), mix(a.blue(), b.blue()));
}

bool NoteChartMap::sameValues(const NoteChartMap& other) const {
  return std::equal(values.begin(), values.end(), other.values.begin(), other.values.end(),
                    [](double a, double b) { return a == b || (std::isnan(a) && std::isnan(b)); });
}

std::vector<QPointF> chartPoints(const NoteChart& chart) {
  std::vector<QPointF> points = chart.points;
  for (const NoteChartSeries& series : chart.series) {
    const std::vector<QPointF>& own = series.points.empty() ? series.marks : series.points;
    points.insert(points.end(), own.begin(), own.end());
  }
  return points;
}

ChartAxes chartAxes(const NoteChart& chart, int most) {
  if (chart.frequencies) {
    double low[2] = {std::numeric_limits<double>::infinity(), std::numeric_limits<double>::infinity()};
    double high[2] = {-std::numeric_limits<double>::infinity(), -std::numeric_limits<double>::infinity()};
    const auto take = [&low, &high](int axis, double value) {
      if (std::isfinite(value)) {
        low[axis] = std::min(low[axis], value);
        high[axis] = std::max(high[axis], value);
      }
    };
    // All that is heard, also where the curve covers less of it: charts of
    // different ranges then compare at a glance.
    take(0, 20.0);
    take(0, 20000.0);
    for (const QPointF& point : chartPoints(chart)) {
      if (point.x() > 0.0 && std::isfinite(point.y())) {
        take(0, point.x());
        take(1, point.y());
      }
    }
    if (!chart.map.isEmpty()) {
      for (const double x : chart.map.x) {
        take(0, x > 0.0 ? x : std::numeric_limits<double>::quiet_NaN());
      }
      for (const double y : chart.map.y) {
        take(1, y);
      }
    }
    if (chart.yRange.second > chart.yRange.first) {
      low[1] = chart.yRange.first;
      high[1] = chart.yRange.second;
    }
    return ChartAxes{chartFrequencyTicks(low[0], high[0]), chartTicks(low[1], high[1], most), false, true, false};
  }
  if (chart.logarithmic) {
    double low[2] = {std::numeric_limits<double>::infinity(), std::numeric_limits<double>::infinity()};
    double high[2] = {0.0, 0.0};
    std::vector<QPointF> points = chartPoints(chart);
    for (const NoteChartSeries& series : chart.series) {
      points.insert(points.end(), series.marks.begin(), series.marks.end());
    }
    for (const QPointF& point : points) {
      const double values[2] = {point.x(), point.y()};
      for (int axis = 0; axis < 2; ++axis) {
        if (std::isfinite(values[axis]) && values[axis] > 0.0) {
          low[axis] = std::min(low[axis], values[axis]);
          high[axis] = std::max(high[axis], values[axis]);
        }
      }
    }
    return ChartAxes{chartLogTicks(low[0], high[0], most), chartLogTicks(low[1], high[1], most), true, false, false};
  }
  double xLow = 0.0;
  double xHigh = 0.0;
  double yLow = 0.0;
  double yHigh = 0.0;
  for (const QPointF& point : chartPoints(chart)) {
    if (!std::isfinite(point.x()) || !std::isfinite(point.y())) {
      continue;
    }
    xLow = std::min(xLow, point.x());
    xHigh = std::max(xHigh, point.x());
    yLow = std::min(yLow, point.y());
    yHigh = std::max(yHigh, point.y());
  }
  if (chart.yRange.second > chart.yRange.first) {
    yLow = chart.yRange.first;
    yHigh = chart.yRange.second;
  }
  return ChartAxes{chartTicks(xLow, xHigh, most), chartTicks(yLow, yHigh, most), false, false, chart.yTurned};
}

QPointF chartPlace(const QPointF& point, const ChartAxes& axes, const QRectF& plot) {
  const auto along = [](double value, const std::vector<double>& ticks, bool logarithmic) {
    if (ticks.size() < 2) {
      return 0.0;
    }
    if (logarithmic) {
      const double first = std::log10(ticks.front());
      return value > 0.0 ? (std::log10(value) - first) / (std::log10(ticks.back()) - first) : 0.0;
    }
    const double span = ticks.back() - ticks.front();
    return span > 0.0 ? (value - ticks.front()) / span : 0.0;
  };
  const double up = along(point.y(), axes.y, axes.logarithmic) * plot.height();
  return QPointF(plot.left() + along(point.x(), axes.x, axes.logarithmic || axes.frequencies) * plot.width(),
                 axes.yTurned ? plot.top() + up : plot.bottom() - up);
}

std::vector<QRectF> chartNamePlaces(const std::vector<QPointF>& marks, const std::vector<QSizeF>& sizes,
                                    const QRectF& plot) {
  constexpr double kGap = 6.0; // the ring's radius and a little
  std::vector<QRectF> places;
  for (std::size_t i = 0; i < marks.size(); ++i) {
    QRectF chosen;
    const QSizeF size = i < sizes.size() ? sizes[i] : QSizeF();
    if (size.width() > 0.0 && size.height() > 0.0 && size.width() <= plot.width()) {
      const QPointF mark = marks[i];
      const double x = std::clamp(mark.x() - size.width() / 2.0, plot.left(), plot.right() - size.width());
      const double y = mark.y() - size.height() / 2.0;
      const QRectF candidates[] = {QRectF(QPointF(x, mark.y() - kGap - size.height()), size),
                                   QRectF(QPointF(mark.x() + kGap, y), size),
                                   QRectF(QPointF(mark.x() - kGap - size.width(), y), size),
                                   QRectF(QPointF(x, mark.y() + kGap), size)};
      for (const QRectF& candidate : candidates) {
        const bool inside = candidate.left() >= plot.left() - 1e-6 && candidate.right() <= plot.right() + 1e-6 &&
                            candidate.top() >= plot.top() - 1e-6 && candidate.bottom() <= plot.bottom() + 1e-6;
        const bool uncovered =
            std::none_of(places.begin(), places.end(),
                         [&candidate](const QRectF& other) { return candidate.intersects(other); }) &&
            std::none_of(marks.begin(), marks.end(),
                         [&candidate](const QPointF& other) { return candidate.contains(other); });
        if (inside && uncovered) {
          chosen = candidate;
          break;
        }
      }
    }
    places.push_back(chosen);
  }
  return places;
}

QString chartLog(const NoteChart& chart) {
  std::vector<QPointF> points = chartPoints(chart);
  // A place without a value is none.
  points.erase(std::remove_if(points.begin(), points.end(),
                              [](const QPointF& point) { return !std::isfinite(point.x()) || !std::isfinite(point.y()); }),
               points.end());
  if (points.empty() && !chart.map.isEmpty()) {
    return QStringLiteral("%1 / %2: map of %3 by %4, %5 to %6")
        .arg(chart.xTitle, chart.yTitle)
        .arg(static_cast<qulonglong>(chart.map.x.size()))
        .arg(static_cast<qulonglong>(chart.map.y.size()))
        .arg(chart.map.lowText, chart.map.highText);
  }
  if (points.empty()) {
    return QStringLiteral("%1 / %2: no points").arg(chart.xTitle, chart.yTitle);
  }
  double xLow = points.front().x();
  double xHigh = xLow;
  double yLow = points.front().y();
  double yHigh = yLow;
  for (const QPointF& point : points) {
    xLow = std::min(xLow, point.x());
    xHigh = std::max(xHigh, point.x());
    yLow = std::min(yLow, point.y());
    yHigh = std::max(yHigh, point.y());
  }
  const auto text = [](double value) { return QString::number(value, 'g', 4); };
  QStringList names;
  for (const NoteChartSeries& series : chart.series) {
    if (!series.name.isEmpty()) {
      names << series.name;
    }
  }
  const QString curves =
      names.isEmpty() ? QString() : QStringLiteral("curves %1; ").arg(names.join(QStringLiteral(", ")));
  QStringList marked;
  for (const NoteChartSeries& series : chart.series) {
    for (std::size_t i = 0; i < series.marks.size(); ++i) {
      const QString name = series.markNames.value(static_cast<qsizetype>(i));
      if (!name.isEmpty()) {
        marked << QStringLiteral("%1 at %2").arg(name, QString::number(series.marks[i].x(), 'g', 3));
      }
    }
  }
  const QString marks =
      marked.isEmpty() ? QString() : QStringLiteral("; marks %1").arg(marked.join(QStringLiteral(", ")));
  return QStringLiteral("%1 / %2: %3%4 points, x %5 to %6, y %7 to %8")
             .arg(chart.xTitle, chart.yTitle, curves)
             .arg(static_cast<qulonglong>(points.size()))
             .arg(text(xLow), text(xHigh), text(chart.yTurned ? yHigh : yLow), text(chart.yTurned ? yLow : yHigh)) +
         marks;
}

} // namespace mitcad
