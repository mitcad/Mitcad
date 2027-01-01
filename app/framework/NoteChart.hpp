// SPDX-License-Identifier: MIT
// A line chart in a panel's note row (InputNote::chart, mitcad#3354: the
// Simulate workspace's Load–Displacement curve drawn; app/simulate/README.md,
// "Charts in panels"): its points in order, joined by straight lines and
// marked, over two axes from zero (or below, for negative values) with
// round ticks and the axes' titles. NoteRow draws it under the note's text
// (NoteRow.cpp); the ticks and the places are worked out here, plain Qt
// Core, so that a unit test reads them.
#pragma once

#include <utility>
#include <vector>

#include <QColor>
#include <QPointF>
#include <QRectF>
#include <QSizeF>
#include <QString>
#include <QStringList>

namespace mitcad {

// The same points, one without a value the same as another without one.
bool sameChartPoints(const std::vector<QPointF>& a, const std::vector<QPointF>& b);

// One of several curves in a chart (mitcad#6123: a flow study's kept results
// beside the present one), told apart by its dash pattern and, in the
// legend under the chart, by its name; an empty name has no legend line.
struct NoteChartSeries {
  QString name;
  // Empty for measured points without a line between them (mitcad#6862):
  // the marks are then the curve's points.
  std::vector<QPointF> points;
  // Places set apart on the curve by a ring (the operating point).
  std::vector<QPointF> marks;
  // A name beside each of `marks`, in their order (a peak's mode,
  // mitcad#6852); fewer or an empty one: no name.
  QStringList markNames{};
  bool operator==(const NoteChartSeries& other) const {
    return name == other.name && sameChartPoints(points, other.points) && marks == other.marks &&
           markNames == other.markNames;
  }
};

// Colored cells under a chart's curves (mitcad#7998: a loudspeaker's level by
// frequency and angle): a value at every x and y, its color from `low` to
// `high`, with the color bar under the chart.
struct NoteChartMap {
  std::vector<double> x;
  std::vector<double> y;
  // By y, then x; not a number: no cell.
  std::vector<double> values;
  double low = 0.0;
  double high = 1.0;
  // What the bar's ends say ("-30 dB", "0 dB").
  QString lowText;
  QString highText;
  // Evenly apart from low to high, for a light and for a dark window.
  std::vector<QColor> colors;
  std::vector<QColor> darkColors;

  bool isEmpty() const { return x.size() < 2 || y.size() < 2 || values.size() != x.size() * y.size(); }
  bool operator==(const NoteChartMap& other) const {
    return x == other.x && y == other.y && sameValues(other) && low == other.low && high == other.high &&
           lowText == other.lowText && highText == other.highText && colors == other.colors &&
           darkColors == other.darkColors;
  }
  // The color of a value, clamped to the range; an invalid one without a
  // value or colors.
  QColor color(double value, bool dark) const;

private:
  // A missing value is the same as a missing value.
  bool sameValues(const NoteChartMap& other) const;
};

struct NoteChart {
  // The axes' titles with their units: "Displacement (mm)", "Load (%)".
  QString xTitle;
  QString yTitle;
  // The points in order (x along, y up), joined in this order.
  std::vector<QPointF> points;
  // Curves with their names, drawn as lines without a dot at each point;
  // the last one wide and solid, those before it dashed.
  std::vector<NoteChartSeries> series{};
  // Both axes in powers of ten (mitcad#6150: an S-N curve); every value is
  // then above zero.
  bool logarithmic = false;
  // A response over frequencies (mitcad#7998): x in powers of ten from 20 Hz
  // to 20 kHz (further where the curves go further), marked "20", "100",
  // "1k", and y as it is, over the curves' own range or `yRange`
  // and not from zero (a level in dB). A value that is not a number breaks
  // its curve.
  bool frequencies = false;
  // The y axis' range instead of the values': its low and high end, what
  // lies outside cut off; equal: the values'.
  std::pair<double, double> yRange{0.0, 0.0};
  NoteChartMap map{};
  // The y axis turned over, its lowest value on top (mitcad#8145: a pressure
  // coefficient, so that a wing's suction is above). Not with a logarithmic
  // chart, frequencies or a map.
  bool yTurned = false;
  // A value that is not a number breaks its curve, as over frequencies;
  // without it the curve goes on to the next one.
  bool gaps = false;

  bool isEmpty() const { return points.empty() && series.empty() && map.isEmpty(); }
  bool operator==(const NoteChart& other) const {
    return xTitle == other.xTitle && yTitle == other.yTitle && points == other.points && series == other.series &&
           logarithmic == other.logarithmic && frequencies == other.frequencies && yRange == other.yRange &&
           map == other.map && yTurned == other.yTurned && gaps == other.gaps;
  }
  bool operator!=(const NoteChart& other) const { return !(*this == other); }
};

// An axis' round ticks from `low` to `high` (low <= high): steps of 1, 2 or
// 5 times a power of ten, at most `most` of them (at least 2), the first
// at or below `low` and the last at or above `high`. A range of no length
// (one value) gets the ticks around it: 0 and 1 for 0, 0 and the value
// rounded up for another.
std::vector<double> chartTicks(double low, double high, int most);

// A tick's text: as short as its step needs ("0", "0.25", "1.5", "120").
QString chartTickText(double value, double step);

// The ticks of a logarithmic axis from `low` to `high` (above zero): 1, 2
// and 5 times powers of ten while there are at most `most`, else whole
// powers of ten, every second or third of them when those are too many.
std::vector<double> chartLogTicks(double low, double high, int most);

// Such a tick's text: "50", "200", and from a thousand a power of ten,
// "10³", "2·10⁴".
QString chartLogTickText(double value);

// The ticks of an axis of frequencies: 1, 2 and 5 times powers of ten from the
// one at or below `low` to the one at or above `high`, all of them; the names
// that have no room are left out as they are drawn. And a tick's name: "50",
// "1k", "20k".
std::vector<double> chartFrequencyTicks(double low, double high);
QString chartFrequencyText(double value);

// The axes' ranges of a chart: from the lower of 0 and the lowest value
// to the higher of 0 and the highest, as ticks of at most `most` each; in
// a logarithmic chart from the lowest to the highest value; frequencies from
// 20 Hz to 20 kHz at the least.
struct ChartAxes {
  std::vector<double> x;
  std::vector<double> y;
  bool logarithmic = false;
  bool frequencies = false; // x alone in powers of ten
  bool yTurned = false;     // the first of `y` on top
};
ChartAxes chartAxes(const NoteChart& chart, int most);

// A point of the chart in `plot` (the rectangle inside the axes): x from
// the first to the last of `axes.x` left to right, y from the first to
// the last of `axes.y` bottom to top, or top to bottom when it is turned.
QPointF chartPlace(const QPointF& point, const ChartAxes& axes, const QRectF& plot);

// Where the names beside the marks at `marks` (in the plot's coordinates) go,
// a rectangle of each one's size: over its mark, else beside or under it, the
// first place inside `plot` that covers no other mark and no name before it;
// null where there is none, and for an empty size.
std::vector<QRectF> chartNamePlaces(const std::vector<QPointF>& marks, const std::vector<QSizeF>& sizes,
                                    const QRectF& plot);

// The chart in one line for the log: "Displacement (mm) / Load (%): 5
// points, x 0 to 0.5, y 0 to 100"; with several curves "Flight speed (m/s) /
// Thrust (N): curves Result 1, Now; 80 points, x 0 to 19.4, y 0 to 6.73".
// Named marks come last: "…; marks Mode 1 at 209, Mode 2 at 418". Of a turned
// axis the value at the bottom comes first: "y 1 to -2.4".
QString chartLog(const NoteChart& chart);

// Every point of the chart, its curves' too.
std::vector<QPointF> chartPoints(const NoteChart& chart);

} // namespace mitcad
