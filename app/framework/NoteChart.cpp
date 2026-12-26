// SPDX-License-Identifier: MIT
// A line chart in a panel's note row (mitcad#3354): see NoteChart.hpp.
#include "NoteChart.hpp"

#include <algorithm>
#include <cmath>
#include <limits>

#include <QStringList>

namespace mitcad {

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

std::vector<QPointF> chartPoints(const NoteChart& chart) {
  std::vector<QPointF> points = chart.points;
  for (const NoteChartSeries& series : chart.series) {
    const std::vector<QPointF>& own = series.points.empty() ? series.marks : series.points;
    points.insert(points.end(), own.begin(), own.end());
  }
  return points;
}

ChartAxes chartAxes(const NoteChart& chart, int most) {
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
    return ChartAxes{chartLogTicks(low[0], high[0], most), chartLogTicks(low[1], high[1], most), true};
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
  return ChartAxes{chartTicks(xLow, xHigh, most), chartTicks(yLow, yHigh, most), false};
}

QPointF chartPlace(const QPointF& point, const ChartAxes& axes, const QRectF& plot) {
  const auto along = [&axes](double value, const std::vector<double>& ticks) {
    if (ticks.size() < 2) {
      return 0.0;
    }
    if (axes.logarithmic) {
      const double first = std::log10(ticks.front());
      return value > 0.0 ? (std::log10(value) - first) / (std::log10(ticks.back()) - first) : 0.0;
    }
    const double span = ticks.back() - ticks.front();
    return span > 0.0 ? (value - ticks.front()) / span : 0.0;
  };
  return QPointF(plot.left() + along(point.x(), axes.x) * plot.width(),
                 plot.bottom() - along(point.y(), axes.y) * plot.height());
}

QString chartLog(const NoteChart& chart) {
  const std::vector<QPointF> points = chartPoints(chart);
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
  return QStringLiteral("%1 / %2: %3%4 points, x %5 to %6, y %7 to %8")
      .arg(chart.xTitle, chart.yTitle, curves)
      .arg(static_cast<qulonglong>(points.size()))
      .arg(text(xLow), text(xHigh), text(yLow), text(yHigh));
}

} // namespace mitcad
