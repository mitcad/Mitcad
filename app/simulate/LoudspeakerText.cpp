// SPDX-License-Identifier: MIT
#include "LoudspeakerText.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <limits>
#include <utility>

#include <QCoreApplication>
#include <QJsonValue>
#include <QRegularExpression>

#include "../framework/ModelMessages.hpp"
#include "FlowStudy.hpp"

namespace mitcad::simulate {
namespace {

constexpr double kNone = std::numeric_limits<double>::quiet_NaN();
// The pressure levels are over, Pa.
constexpr double kQuietest = 2e-5;
// A picture of a level goes this far under its loudest place, dB.
constexpr double kPictureDepth = 40.0;
// A directivity map goes this far under straight ahead, dB.
constexpr double kMapDepth = 30.0;
// From here on the air in a port is heard, m/s (the model's LOUD_PORT).
constexpr double kLoudPort = 17.0;

const QString kKind = QStringLiteral("loudspeaker");

// The texts of this file, in the context "Loudspeaker".
struct Words {
  Q_DECLARE_TR_FUNCTIONS(Loudspeaker)
};

QJsonObject part(const QJsonObject& of, const char* key) { return of.value(QLatin1String(key)).toObject(); }
QJsonArray list(const QJsonObject& of, const char* key) { return of.value(QLatin1String(key)).toArray(); }
QString word(const QJsonObject& of, const char* key) { return of.value(QLatin1String(key)).toString(); }

double number(const QJsonValue& value) { return value.isDouble() ? value.toDouble() : kNone; }
double number(const QJsonObject& of, const char* key) { return number(of.value(QLatin1String(key))); }

// A value in the shown unit: "12.4 L", "0.44 ft³".
QString shown(double value, const char* unit, const Units& units) {
  return flowText(QString(), value, QString::fromUtf8(unit), units, kKind);
}

// "Excursion (mm)".
QString title(const QString& name, const QString& unit) { return QStringLiteral("%1 (%2)").arg(name, unit); }

QJsonObject pageOf(const QJsonObject& results, const QString& page) {
  return part(results, page == QLatin1String(kInsidePage)    ? "inside"
                       : page == QLatin1String(kOutsidePage) ? "outside"
                                                             : "box");
}

std::vector<QPointF> points(const QJsonArray& frequencies, const QJsonArray& values, double size = 1.0) {
  std::vector<QPointF> out;
  for (qsizetype i = 0; i < std::min(frequencies.size(), values.size()); ++i) {
    out.emplace_back(frequencies.at(i).toDouble(), number(values.at(i)) / size);
  }
  return out;
}

// A phase within half a turn; where it jumps to the other end the curve
// breaks.
std::vector<QPointF> wrapped(const std::vector<QPointF>& curve) {
  std::vector<QPointF> out;
  double before = kNone;
  for (const QPointF& point : curve) {
    const double angle = std::remainder(point.y(), 360.0);
    if (std::isfinite(before) && std::abs(angle - before) > 180.0) {
      out.emplace_back(point.x(), kNone);
    }
    out.emplace_back(point.x(), angle);
    before = angle;
  }
  return out;
}

void add(NoteChart& chart, const QString& name, std::vector<QPointF> curve) {
  NoteChartSeries series;
  series.name = name;
  series.points = std::move(curve);
  chart.series.push_back(std::move(series));
}

std::pair<double, double> range(const NoteChart& chart) {
  double low = std::numeric_limits<double>::infinity();
  double high = -std::numeric_limits<double>::infinity();
  for (const QPointF& point : chartPoints(chart)) {
    if (std::isfinite(point.y())) {
      low = std::min(low, point.y());
      high = std::max(high, point.y());
    }
  }
  return {low, high};
}

// A level's range: from its loudest place up to `depth` under it, so that a
// deep notch or the lowest bass does not press the rest flat.
void levelRange(NoteChart& chart, double depth = 50.0) {
  const auto [low, high] = range(chart);
  if (std::isfinite(high)) {
    const double top = std::ceil((high + 1.0) / 5.0) * 5.0;
    chart.yRange = {std::max(top - depth, std::floor((low - 1.0) / 5.0) * 5.0), top};
  }
}

// A size's range: from zero.
void sizeRange(NoteChart& chart) {
  const double high = range(chart).second;
  if (std::isfinite(high) && high > 0.0) {
    chart.yRange = {0.0, high};
  }
}

NoteChart chartOf(const QString& yTitle) {
  NoteChart chart;
  chart.frequencies = true;
  chart.xTitle = title(Words::tr("Frequency"), QStringLiteral("Hz"));
  chart.yTitle = yTitle;
  return chart;
}

// A line over all frequencies at one value.
std::vector<QPointF> level(const QJsonArray& frequencies, double value) {
  return frequencies.isEmpty() ? std::vector<QPointF>()
                               : std::vector<QPointF>{{frequencies.first().toDouble(), value},
                                                      {frequencies.last().toDouble(), value}};
}

// Each amplifier's impedance or its phase, the first one last.
void addImpedance(NoteChart& chart, const QJsonArray& frequencies, const QJsonArray& amplifiers, const char* key,
                  const QString& name) {
  for (qsizetype i = amplifiers.size() - 1; i >= 0; --i) {
    const std::vector<QPointF> curve = points(frequencies, list(amplifiers.at(i).toObject(), key));
    const QString own = amplifiers.size() > 1 ? Words::tr("Amplifier %1").arg(i + 1) : name;
    add(chart, own, chart.yRange.second > chart.yRange.first ? wrapped(curve) : curve);
  }
}

void addMeasured(NoteChart& chart, const QJsonArray& measured) {
  for (const QJsonValue& value : measured) {
    const QJsonObject own = value.toObject();
    std::vector<QPointF> curve;
    for (const QJsonValue& at : list(own, "points")) {
      const QJsonArray point = at.toArray();
      const double frequency = point.at(0).toDouble();
      if (frequency >= 10.0 && frequency <= 25000.0) {
        curve.emplace_back(frequency, point.at(1).toDouble());
      }
    }
    if (!curve.empty()) {
      add(chart, Words::tr("%1, measured").arg(word(own, "name")), std::move(curve));
    }
  }
}

// A page's own level with its ways and what was measured, dB.
NoteChart levelChart(const LoudspeakerCurves& curves, const QJsonArray& frequencies, const QJsonArray& level,
                     const QJsonArray& ways) {
  NoteChart chart = chartOf(title(Words::tr("Level"), QStringLiteral("dB")));
  addMeasured(chart, curves.measuredLevel);
  if (ways.size() > 1) {
    for (const QJsonValue& way : ways) {
      add(chart, word(way.toObject(), "name"), points(frequencies, list(way.toObject(), "level")));
    }
  }
  add(chart, chart.series.empty() ? QString() : Words::tr("Together"), points(frequencies, level));
  return chart;
}

NoteChart boxChart(const LoudspeakerCurves& curves, const QString& curve, const Units& units) {
  const QJsonObject box = part(curves.results, "box");
  const QJsonArray frequencies = list(box, "frequencies");
  if (curve == QLatin1String("phase")) {
    NoteChart chart = chartOf(title(Words::tr("Phase"), QStringLiteral("°")));
    chart.yRange = {-180.0, 180.0};
    add(chart, QString(), wrapped(points(frequencies, list(box, "phase"))));
    return chart;
  }
  if (curve == QLatin1String("group_delay")) {
    NoteChart chart = chartOf(title(Words::tr("Group delay"), QStringLiteral("ms")));
    add(chart, QString(), points(frequencies, list(box, "group_delay")));
    return chart;
  }
  if (curve == QLatin1String("impedance")) {
    NoteChart chart = chartOf(title(Words::tr("Impedance"), QStringLiteral("Ω")));
    addMeasured(chart, curves.measuredImpedance);
    addImpedance(chart, frequencies, list(box, "impedance"), "size",
                 chart.series.empty() ? QString() : Words::tr("Calculated"));
    sizeRange(chart);
    return chart;
  }
  if (curve == QLatin1String("impedance_phase")) {
    NoteChart chart = chartOf(title(Words::tr("Impedance phase"), QStringLiteral("°")));
    chart.yRange = {-90.0, 90.0};
    addImpedance(chart, frequencies, list(box, "impedance"), "phase", QString());
    return chart;
  }
  if (curve == QLatin1String("excursion")) {
    const QuantityUnit unit = flowUnit(QStringLiteral("mm"), units);
    NoteChart chart = chartOf(title(Words::tr("Cone's excursion"), unit.name));
    for (const QJsonValue& value : list(box, "drivers")) {
      const QJsonObject driver = value.toObject();
      const double most = number(driver, "xmax");
      if (std::isfinite(most)) {
        add(chart, Words::tr("%1, largest allowed").arg(word(driver, "name")), level(frequencies, most / unit.size));
      }
      add(chart, word(driver, "name"), points(frequencies, list(driver, "excursion"), unit.size));
    }
    sizeRange(chart);
    return chart;
  }
  if (curve == QLatin1String("port_speed")) {
    const QuantityUnit unit = flowUnit(QStringLiteral("m/s"), units);
    NoteChart chart = chartOf(title(Words::tr("Air speed in the port"), unit.name));
    add(chart, Words::tr("Heard from here on"), level(frequencies, kLoudPort / unit.size));
    for (const QJsonValue& port : list(box, "ports")) {
      add(chart, word(port.toObject(), "name"), points(frequencies, list(port.toObject(), "speed"), unit.size));
    }
    sizeRange(chart);
    return chart;
  }
  NoteChart chart;
  if (curve == QLatin1String("loudest")) {
    chart = chartOf(title(Words::tr("Level"), QStringLiteral("dB")));
    add(chart, Words::tr("At the study's voltage"), points(frequencies, list(box, "level")));
    add(chart, Words::tr("Largest by excursion and power"), points(frequencies, list(box, "loudest")));
  } else {
    chart = levelChart(curves, frequencies, list(box, "level"), list(box, "ways"));
  }
  levelRange(chart);
  return chart;
}

NoteChart insideChart(const LoudspeakerCurves& curves, const QString& curve, const Units& units) {
  const QJsonObject inside = part(curves.results, "inside");
  const QJsonArray frequencies = list(inside, "frequencies");
  if (curve == QLatin1String("panels")) {
    const QuantityUnit unit = flowUnit(QStringLiteral("mm/s"), units);
    NoteChart chart = chartOf(title(Words::tr("Panel's speed"), unit.name));
    // The ones that move the most, the liveliest last.
    std::vector<std::pair<double, QJsonObject>> panels;
    for (const QJsonValue& value : list(inside, "panels")) {
      double most = 0.0;
      for (const QJsonValue& speed : list(value.toObject(), "share")) {
        most = std::max(most, speed.toDouble());
      }
      panels.emplace_back(most, value.toObject());
    }
    std::stable_sort(panels.begin(), panels.end(), [](const auto& a, const auto& b) { return a.first < b.first; });
    for (std::size_t i = panels.size() > 5 ? panels.size() - 5 : 0; i < panels.size(); ++i) {
      add(chart, word(panels[i].second, "name"),
          points(frequencies, list(panels[i].second, "share"), unit.size));
    }
    sizeRange(chart);
    return chart;
  }
  if (curve == QLatin1String("impedance")) {
    NoteChart chart = chartOf(title(Words::tr("Impedance"), QStringLiteral("Ω")));
    addMeasured(chart, curves.measuredImpedance);
    addImpedance(chart, frequencies, list(inside, "impedance"), "size",
                 chart.series.empty() ? QString() : Words::tr("Calculated"));
    sizeRange(chart);
    return chart;
  }
  if (curve == QLatin1String("difference")) {
    NoteChart chart = chartOf(title(Words::tr("Beside Box Response"), QStringLiteral("dB")));
    std::vector<QPointF> own = points(frequencies, list(inside, "level"));
    const std::vector<QPointF> box = points(frequencies, list(inside, "box_level"));
    for (std::size_t i = 0; i < std::min(own.size(), box.size()); ++i) {
      own[i].setY(own[i].y() - box[i].y());
    }
    add(chart, QString(), std::move(own));
    return chart;
  }
  NoteChart chart = chartOf(title(Words::tr("Level"), QStringLiteral("dB")));
  addMeasured(chart, curves.measuredLevel);
  add(chart, Words::tr("Box Response"), points(frequencies, list(inside, "box_level")));
  add(chart, Words::tr("With air and walls"), points(frequencies, list(inside, "level")));
  levelRange(chart);
  return chart;
}

// The column of `angle` in the directivity's angles; -1 without one.
int angleAt(const QJsonArray& angles, double angle) {
  int best = -1;
  double away = std::numeric_limits<double>::infinity();
  for (int i = 0; i < angles.size(); ++i) {
    const double off = std::abs(angles.at(i).toDouble() - angle);
    if (off < away) {
      away = off;
      best = i;
    }
  }
  return best;
}

std::vector<QPointF> atAngle(const QJsonObject& outside, bool vertical, int column) {
  const QJsonArray frequencies = list(outside, "frequencies");
  const QJsonArray rows = list(outside, vertical ? "vertical" : "horizontal");
  std::vector<QPointF> out;
  for (qsizetype i = 0; i < std::min(frequencies.size(), rows.size()); ++i) {
    out.emplace_back(frequencies.at(i).toDouble(), number(rows.at(i).toArray().at(column)));
  }
  return out;
}

QString angleText(bool vertical, double angle) {
  const QString size = QString::number(std::abs(angle), 'g', 3);
  return angle == 0.0 ? Words::tr("Straight ahead")
                      : (vertical ? (angle > 0.0 ? Words::tr("%1° up") : Words::tr("%1° down"))
                                  : (angle > 0.0 ? Words::tr("%1° to the right") : Words::tr("%1° to the left")))
                            .arg(size);
}

NoteChart outsideChart(const LoudspeakerCurves& curves, const QString& curve, ColorScale colors) {
  const QJsonObject outside = part(curves.results, "outside");
  const QJsonArray frequencies = list(outside, "frequencies");
  const QJsonArray angles = list(outside, "angles");
  const bool upright = curve == QLatin1String("vertical") || curve == QLatin1String("vertical_map");
  if (curve == QLatin1String("angle")) {
    const int column = angleAt(angles, curves.angle);
    NoteChart chart = chartOf(title(Words::tr("Level"), QStringLiteral("dB")));
    add(chart, angleText(false, 0.0), atAngle(outside, curves.vertical, angleAt(angles, 0.0)));
    add(chart, angleText(curves.vertical, column < 0 ? 0.0 : angles.at(column).toDouble()),
        atAngle(outside, curves.vertical, column));
    levelRange(chart);
    return chart;
  }
  if (curve == QLatin1String("horizontal") || curve == QLatin1String("vertical")) {
    NoteChart chart = chartOf(title(Words::tr("Level"), QStringLiteral("dB")));
    for (const double angle : {90.0, 60.0, 30.0, 0.0}) {
      const int column = angleAt(angles, angle);
      if (column >= 0) {
        add(chart, angleText(upright, angles.at(column).toDouble()), atAngle(outside, upright, column));
      }
    }
    levelRange(chart);
    return chart;
  }
  if (curve == QLatin1String("horizontal_map") || curve == QLatin1String("vertical_map")) {
    NoteChart chart = chartOf(upright ? title(Words::tr("Up from the axis"), QStringLiteral("°"))
                                      : title(Words::tr("Right from the axis"), QStringLiteral("°")));
    const QJsonArray rows = list(outside, upright ? "vertical" : "horizontal");
    const int ahead = angleAt(angles, 0.0);
    for (const QJsonValue& angle : angles) {
      chart.map.y.push_back(angle.toDouble());
    }
    const qsizetype count = std::min(frequencies.size(), rows.size());
    for (qsizetype i = 0; i < count; ++i) {
      chart.map.x.push_back(frequencies.at(i).toDouble());
    }
    for (int j = 0; j < angles.size(); ++j) {
      for (qsizetype i = 0; i < count; ++i) {
        const QJsonArray row = rows.at(i).toArray();
        chart.map.values.push_back(number(row.at(j)) - number(row.at(ahead)));
      }
    }
    chart.map.low = -kMapDepth;
    chart.map.high = 0.0;
    chart.map.lowText = withUnit(QStringLiteral("-30"), QStringLiteral("dB"));
    chart.map.highText = withUnit(QStringLiteral("0"), QStringLiteral("dB"));
    ResultsMesh scale;
    scale.colorScale = colors;
    chart.map.colors = scale.scaleColors(false);
    chart.map.darkColors = scale.scaleColors(true);
    if (!chart.map.y.empty()) {
      chart.yRange = {chart.map.y.front(), chart.map.y.back()};
    }
    return chart;
  }
  if (curve == QLatin1String("power")) {
    NoteChart chart = chartOf(title(Words::tr("Sound power"), QStringLiteral("dB")));
    add(chart, QString(), points(frequencies, list(outside, "power")));
    levelRange(chart);
    return chart;
  }
  if (curve == QLatin1String("directivity_index")) {
    NoteChart chart = chartOf(title(Words::tr("Directivity index"), QStringLiteral("dB")));
    add(chart, QString(), points(frequencies, list(outside, "directivity_index")));
    return chart;
  }
  if (curve == QLatin1String("edges")) {
    NoteChart chart = chartOf(title(Words::tr("Beside an endless wall"), QStringLiteral("dB")));
    for (const QJsonValue& edge : list(outside, "edges")) {
      add(chart, word(edge.toObject(), "name"), points(frequencies, list(edge.toObject(), "level")));
    }
    return chart;
  }
  if (curve == QLatin1String("walls")) {
    NoteChart chart = chartOf(title(Words::tr("Walls beside the drivers"), QStringLiteral("dB")));
    // The loudest panels, then all together.
    std::vector<std::pair<double, QJsonObject>> panels;
    for (const QJsonValue& value : list(outside, "panels")) {
      double most = -std::numeric_limits<double>::infinity();
      for (const QJsonValue& share : list(value.toObject(), "share")) {
        most = share.isDouble() ? std::max(most, share.toDouble()) : most;
      }
      panels.emplace_back(most, value.toObject());
    }
    std::stable_sort(panels.begin(), panels.end(), [](const auto& a, const auto& b) { return a.first < b.first; });
    for (std::size_t i = panels.size() > 4 ? panels.size() - 4 : 0; i < panels.size(); ++i) {
      add(chart, word(panels[i].second, "name"), points(frequencies, list(panels[i].second, "share")));
    }
    add(chart, Words::tr("All walls"), points(frequencies, list(outside, "walls")));
    levelRange(chart, 60.0);
    return chart;
  }
  if (curve == QLatin1String("phase")) {
    NoteChart chart = chartOf(title(Words::tr("Phase"), QStringLiteral("°")));
    chart.yRange = {-180.0, 180.0};
    add(chart, QString(), wrapped(points(frequencies, list(outside, "phase"))));
    return chart;
  }
  NoteChart chart = levelChart(curves, frequencies, list(outside, "level"), list(outside, "ways"));
  levelRange(chart);
  return chart;
}

NoteChart crossoverChart(const LoudspeakerCurves& curves, const QString& curve) {
  const QJsonObject& own = curves.crossover;
  const QJsonArray frequencies = list(own, "frequencies");
  if (curve == QLatin1String("impedance")) {
    NoteChart chart = chartOf(title(Words::tr("Impedance"), QStringLiteral("Ω")));
    addImpedance(chart, frequencies, list(own, "impedance"), "size", QString());
    sizeRange(chart);
    return chart;
  }
  if (curve == QLatin1String("phase")) {
    NoteChart chart = chartOf(title(Words::tr("Phase"), QStringLiteral("°")));
    chart.yRange = {-180.0, 180.0};
    for (const QJsonValue& way : list(own, "way_curves")) {
      add(chart, word(way.toObject(), "name"), wrapped(points(frequencies, list(way.toObject(), "phase"))));
    }
    return chart;
  }
  NoteChart chart = chartOf(title(Words::tr("Level"), QStringLiteral("dB")));
  if (curve != QLatin1String("alone")) {
    add(chart, Words::tr("Target"), points(frequencies, list(part(own, "target"), "curve")));
  }
  for (const QJsonValue& way : list(own, "way_curves")) {
    add(chart, word(way.toObject(), "name"), points(frequencies, list(way.toObject(), "level")));
  }
  add(chart, Words::tr("Together"), points(frequencies, list(own, "level")));
  levelRange(chart);
  return chart;
}

void row(NoteTable& table, const QString& name, const QString& value, bool marked = false,
         const QString& tooltip = QString()) {
  NoteTable::Line line;
  line.name = name;
  line.cells = {value};
  line.marked = marked;
  line.tooltip = tooltip;
  table.lines.push_back(std::move(line));
}

QString hertz(double frequency, const Units& units) { return shown(frequency, "Hz", units); }

QString boxTypeText(const QString& kind) {
  return kind == QLatin1String("vented")             ? Words::tr("Vented box")
         : kind == QLatin1String("passive_radiator") ? Words::tr("Box with a passive radiator")
         : kind == QLatin1String("band_pass")        ? Words::tr("Band-pass box")
                                                     : Words::tr("Closed box");
}

void impedanceRows(NoteTable& table, const QJsonArray& amplifiers, double least, const Units& units) {
  for (qsizetype i = 0; i < amplifiers.size(); ++i) {
    const QJsonObject own = amplifiers.at(i).toObject();
    const double lowest = number(own, "lowest");
    const bool low = std::isfinite(least) && lowest < least;
    row(table, amplifiers.size() > 1 ? Words::tr("Lowest impedance of amplifier %1").arg(i + 1) : Words::tr("Lowest impedance"),
        Words::tr("%1 at %2").arg(shown(lowest, "Ω", units), hertz(number(own, "lowest_at"), units)), low,
        low ? Words::tr("Lower than the amplifier may see: %1").arg(shown(least, "Ω", units)) : QString());
  }
}

// What a side of a driver opens to.
QString sideText(const QJsonValue& side) {
  if (side.isObject()) {
    return Words::tr("Chamber %1").arg(side.toObject().value(QStringLiteral("chamber")).toInt() + 1);
  }
  if (side.toString() == QLatin1String("closed")) {
    return Words::tr("Closed");
  }
  return side.toString() == QLatin1String("outside") ? Words::tr("Outside") : QStringLiteral("–");
}

QStringList messages(const QJsonArray& words) {
  QStringList out;
  for (const QJsonValue& value : words) {
    out << modelMessage(value.toString());
  }
  return out;
}

QString partText(const QJsonObject& own) {
  const double value = number(own, "value");
  return withUnit(QString::number(value, 'g', 3), word(own, "unit"));
}

std::vector<float> floats(const QJsonArray& values, double size = 1.0) {
  std::vector<float> out;
  out.reserve(static_cast<std::size_t>(values.size()));
  for (const QJsonValue& value : values) {
    out.push_back(static_cast<float>(value.toDouble() * size));
  }
  return out;
}

double levelOf(double re, double im) {
  const double size = std::hypot(re, im);
  return size > 0.0 ? 20.0 * std::log10(size / kQuietest) : kNone;
}

// The diagonal of the box around a mesh's points, mm.
double extentOf(const std::vector<float>& points) {
  std::array<double, 3> low{};
  std::array<double, 3> high{};
  for (std::size_t i = 0; i < points.size(); ++i) {
    const double at = static_cast<double>(points[i]);
    low[i % 3] = i < 3 ? at : std::min(low[i % 3], at);
    high[i % 3] = i < 3 ? at : std::max(high[i % 3], at);
  }
  return std::hypot(high[0] - low[0], high[1] - low[1], high[2] - low[2]);
}

FlowPoint3 placeOf(const QJsonArray& at) {
  return {at.at(0).toDouble(), at.at(1).toDouble(), at.at(2).toDouble()};
}

} // namespace

// ---------------------------------------------------------------------------
// The pages

bool loudspeakerPageSolved(const QJsonObject& results, const QString& page) {
  // A radiation stopped before its first frequency has nothing to show.
  return !list(pageOf(results, page), "frequencies").isEmpty();
}

QString loudspeakerMissing(const QJsonObject& results, const QJsonObject& values, const QString& page) {
  if (loudspeakerPageSolved(results, page)) {
    return QString();
  }
  const bool inside = page == QLatin1String(kInsidePage);
  if (!inside && page != QLatin1String(kOutsidePage)) {
    return Words::tr("The box is not ready: the Box panel says why.");
  }
  const QJsonObject own = part(values, inside ? "air_and_walls" : "radiation");
  if (!own.value(QStringLiteral("solve")).toBool(true)) {
    return inside ? Words::tr("Air and Walls is off in Loudspeaker Settings.")
                  : Words::tr("Radiation is off in Loudspeaker Settings.");
  }
  if (results.value(QStringLiteral("out_of_date")).toBool()) {
    return inside ? Words::tr("The design changed since Air and Walls was solved. Solve it again.")
                  : Words::tr("The design changed since the radiation was solved. Solve it again.");
  }
  return inside ? Words::tr("Air and Walls is not solved yet. Solve works out the air inside and how the walls move.")
                : Words::tr("The radiation is not solved yet. Solve works out the sound around the box.");
}

LoudspeakerChoices loudspeakerCurves(const QJsonObject& results, const QString& page) {
  LoudspeakerChoices out;
  const auto offer = [&out](const char* key, const char* name) { 
    out.append({QString::fromLatin1(key), QCoreApplication::translate("Loudspeaker", name)});
   };
  if (page == QLatin1String(kInsidePage)) {
    offer("level", QT_TRANSLATE_NOOP("Loudspeaker", "Level"));
    offer("difference", QT_TRANSLATE_NOOP("Loudspeaker", "Difference from Box Response"));
    if (part(results, "inside").value(QStringLiteral("walls_moved")).toBool()) {
      offer("panels", QT_TRANSLATE_NOOP("Loudspeaker", "Panels' Speed"));
    }
    offer("impedance", QT_TRANSLATE_NOOP("Loudspeaker", "Impedance"));
  } else if (page == QLatin1String(kOutsidePage)) {
    offer("level", QT_TRANSLATE_NOOP("Loudspeaker", "Level at the Listener"));
    offer("angle", QT_TRANSLATE_NOOP("Loudspeaker", "Level at an Angle"));
    offer("horizontal", QT_TRANSLATE_NOOP("Loudspeaker", "Directivity to the Side"));
    offer("horizontal_map", QT_TRANSLATE_NOOP("Loudspeaker", "Directivity Map to the Sides"));
    offer("vertical", QT_TRANSLATE_NOOP("Loudspeaker", "Directivity Upwards"));
    offer("vertical_map", QT_TRANSLATE_NOOP("Loudspeaker", "Directivity Map Up and Down"));
    offer("phase", QT_TRANSLATE_NOOP("Loudspeaker", "Phase"));
    offer("power", QT_TRANSLATE_NOOP("Loudspeaker", "Sound Power"));
    offer("directivity_index", QT_TRANSLATE_NOOP("Loudspeaker", "Directivity Index"));
    offer("edges", QT_TRANSLATE_NOOP("Loudspeaker", "Edges' Effect"));
    if (!list(part(results, "outside"), "panels").isEmpty()) {
      offer("walls", QT_TRANSLATE_NOOP("Loudspeaker", "Walls' Sound"));
    }
  } else if (page == QLatin1String(kCrossoverPage)) {
    offer("level", QT_TRANSLATE_NOOP("Loudspeaker", "Level and Target"));
    offer("alone", QT_TRANSLATE_NOOP("Loudspeaker", "Level by Driver Group"));
    offer("phase", QT_TRANSLATE_NOOP("Loudspeaker", "Phase"));
    offer("impedance", QT_TRANSLATE_NOOP("Loudspeaker", "Impedance"));
  } else {
    offer("level", QT_TRANSLATE_NOOP("Loudspeaker", "Level"));
    offer("loudest", QT_TRANSLATE_NOOP("Loudspeaker", "Largest Level"));
    offer("phase", QT_TRANSLATE_NOOP("Loudspeaker", "Phase"));
    offer("group_delay", QT_TRANSLATE_NOOP("Loudspeaker", "Group Delay"));
    offer("impedance", QT_TRANSLATE_NOOP("Loudspeaker", "Impedance"));
    offer("impedance_phase", QT_TRANSLATE_NOOP("Loudspeaker", "Impedance Phase"));
    offer("excursion", QT_TRANSLATE_NOOP("Loudspeaker", "Cone's Excursion"));
    if (!list(part(results, "box"), "ports").isEmpty()) {
      offer("port_speed", QT_TRANSLATE_NOOP("Loudspeaker", "Air Speed in the Port"));
    }
  }
  return out;
}

NoteChart loudspeakerChart(const LoudspeakerCurves& curves, const QString& page, const QString& curve,
                           const Units& units, ColorScale colors) {
  if (!loudspeakerPageSolved(curves.results, page)) {
    return NoteChart();
  }
  if (page == QLatin1String(kInsidePage)) {
    return insideChart(curves, curve, units);
  }
  if (page == QLatin1String(kOutsidePage)) {
    return outsideChart(curves, curve, colors);
  }
  return page == QLatin1String(kCrossoverPage) ? crossoverChart(curves, curve) : boxChart(curves, curve, units);
}

NoteTable loudspeakerNumbers(const LoudspeakerCurves& curves, const QString& page, const Units& units) {
  NoteTable table;
  const QJsonObject own = pageOf(curves.results, page);
  if (own.isEmpty()) {
    return table;
  }
  if (page == QLatin1String(kInsidePage)) {
    const QJsonObject most = part(own, "liveliest");
    if (!most.isEmpty()) {
      row(table, Words::tr("Moves the most"),
          Words::tr("%1 at %2").arg(word(most, "panel"), hertz(number(most, "frequency"), units)));
      row(table, Words::tr("Its speed"), shown(number(most, "speed"), "mm/s", units));
    }
    for (const QJsonValue& value : list(own, "air_resonances")) {
      const QJsonObject open = value.toObject();
      if (open.value(QStringLiteral("tuning")).toBool()) {
        row(table, Words::tr("Tuning of %1").arg(word(open, "port")), hertz(number(open, "frequency"), units));
      }
    }
    int waves = 0;
    for (const QJsonValue& value : list(own, "standing_waves")) {
      const QJsonObject wave = value.toObject();
      if (++waves > 6) {
        break;
      }
      const auto share = [&wave](const char* key) {
        return withUnit(QString::number(qRound(100.0 * number(wave, key))), QStringLiteral("%"));
      };
      const QString frequency = hertz(number(wave, "frequency"), units);
      // A box without a port to the outside has the driver's share alone.
      row(table, Words::tr("Standing wave %1").arg(waves),
          std::isfinite(number(wave, "port_meets"))
              ? Words::tr("%1, met %2 by %3 and %4 by %5")
                    .arg(frequency, share("meets"), word(wave, "driver"), share("port_meets"), word(wave, "port"))
              : Words::tr("%1, met %2 by %3").arg(frequency, share("meets"), word(wave, "driver")));
    }
    int modes = 0;
    for (const QJsonValue& value : list(own, "wall_modes")) {
      const QJsonObject mode = value.toObject();
      if (++modes > 6) {
        break;
      }
      row(table, Words::tr("Wall mode %1").arg(modes),
          Words::tr("%1, %2").arg(hertz(number(mode, "frequency"), units), word(mode, "panel")));
    }
    return table;
  }
  if (page == QLatin1String(kOutsidePage)) {
    row(table, Words::tr("Solved frequencies"),
        Words::tr("%1 of %2").arg(own.value(QStringLiteral("solved")).toInt()).arg(own.value(QStringLiteral("wanted")).toInt()));
    const QJsonArray frequencies = list(own, "frequencies");
    const QJsonArray coverage = list(own, "coverage");
    for (const double wanted : {1000.0, 5000.0, 10000.0}) {
      for (int i = 0; i < frequencies.size(); ++i) {
        if (std::abs(std::log2(frequencies.at(i).toDouble() / wanted)) > 0.03) {
          continue;
        }
        const QJsonArray angles = coverage.at(i).toArray();
        const auto side = [&angles](int k) {
          return angles.at(k).isDouble() ? QStringLiteral("%1°").arg(qRound(angles.at(k).toDouble()))
                                         : Words::tr("all the way");
        };
        row(table, Words::tr("Within 6 dB at %1").arg(hertz(wanted, units)),
            Words::tr("%1 left, %2 right, %3 down, %4 up").arg(side(0), side(1), side(2), side(3)));
        break;
      }
    }
    double loudest = -std::numeric_limits<double>::infinity();
    double at = 0.0;
    const QJsonArray walls = list(own, "walls");
    for (int i = 0; i < std::min(walls.size(), frequencies.size()); ++i) {
      if (walls.at(i).isDouble() && walls.at(i).toDouble() > loudest) {
        loudest = walls.at(i).toDouble();
        at = frequencies.at(i).toDouble();
      }
    }
    if (std::isfinite(loudest)) {
      row(table, Words::tr("Walls beside the drivers, at the most"),
          Words::tr("%1 at %2").arg(shown(loudest, "dB", units), hertz(at, units)));
    }
    impedanceRows(table, list(own, "impedance"), kNone, units);
    return table;
  }
  if (page == QLatin1String(kCrossoverPage)) {
    const QJsonObject target = part(curves.crossover, "target");
    if (!target.isEmpty()) {
      row(table, Words::tr("Largest difference from the target"), shown(number(target, "largest_difference"), "dB", units));
    }
    impedanceRows(table, list(curves.crossover, "impedance"), number(curves.crossover, "least_impedance"), units);
    const QJsonArray ways = list(curves.crossover, "ways");
    for (int way = 0; way < ways.size(); ++way) {
      QStringList parts;
      for (const QJsonValue& value : list(curves.crossover, "parts")) {
        if (value.toObject().value(QStringLiteral("way")).toInt() == way) {
          parts << partText(value.toObject());
        }
      }
      if (!parts.isEmpty()) {
        row(table, Words::tr("Parts of %1").arg(word(ways.at(way).toObject(), "name")), parts.join(QStringLiteral(", ")));
      }
    }
    return table;
  }
  row(table, Words::tr("Box"), boxTypeText(word(own, "box_type")));
  const QJsonArray chambers = list(own, "chambers");
  for (int i = 0; i < chambers.size(); ++i) {
    const QJsonObject chamber = chambers.at(i).toObject();
    row(table, chambers.size() > 1 ? Words::tr("Volume of chamber %1").arg(i + 1) : Words::tr("Volume"),
        shown(number(chamber, "volume"), "L", units));
    if (const double resonance = number(chamber, "resonance"); std::isfinite(resonance)) {
      row(table, Words::tr("Resonance with the driver"), hertz(resonance, units));
    }
  }
  for (const QJsonValue& value : list(own, "tunings")) {
    const QJsonObject tuning = value.toObject();
    row(table, Words::tr("Tuning of %1").arg(word(tuning, "by")), hertz(number(tuning, "frequency"), units));
  }
  if (const double limit = number(own, "lower_limit"); std::isfinite(limit)) {
    row(table, Words::tr("3 dB down at"), hertz(limit, units));
  }
  impedanceRows(table, list(own, "impedance"), kNone, units);
  const auto largest = [](const QJsonArray& values) {
    double most = 0.0;
    for (const QJsonValue& value : values) {
      most = std::max(most, value.toDouble());
    }
    return most;
  };
  for (const QJsonValue& value : list(own, "drivers")) {
    const QJsonObject driver = value.toObject();
    const double most = largest(list(driver, "excursion"));
    const double allowed = number(driver, "xmax");
    const bool over = std::isfinite(allowed) && most > allowed;
    row(table, Words::tr("Largest excursion of %1").arg(word(driver, "name")),
        std::isfinite(allowed) ? Words::tr("%1 of %2").arg(shown(most, "mm", units), shown(allowed, "mm", units))
                               : shown(most, "mm", units),
        over, over ? Words::tr("More than the driver allows") : QString());
  }
  for (const QJsonValue& value : list(own, "ports")) {
    const QJsonObject port = value.toObject();
    const double most = largest(list(port, "speed"));
    row(table, Words::tr("Air speed in %1").arg(word(port, "name")), shown(most, "m/s", units), most > kLoudPort,
        most > kLoudPort ? Words::tr("Air this fast is heard") : QString());
  }
  return table;
}

QStringList loudspeakerWarnings(const QJsonObject& results, const QString& page) {
  QStringList out = messages(list(pageOf(results, page), "warnings"));
  const QJsonObject outside = part(results, "outside");
  if (page == QLatin1String(kOutsidePage) && !outside.isEmpty() &&
      !outside.value(QStringLiteral("complete")).toBool(true)) {
    out << Words::tr("The solve was stopped: Solve goes on from what is solved.");
  }
  // A cone above the frequency where it moves as one piece.
  const QJsonArray frequencies = list(pageOf(results, page), "frequencies");
  const double highest = frequencies.isEmpty() ? 0.0 : frequencies.last().toDouble();
  if (page == QLatin1String(kOutsidePage) || page == QLatin1String(kCrossoverPage)) {
    for (const QJsonValue& value : list(part(results, "box"), "drivers")) {
      const QJsonObject driver = value.toObject();
      const double rigid = number(driver, "rigid_until");
      const double measured = number(driver, "measured_from");
      if (std::isfinite(rigid) && rigid < highest && !(measured <= rigid * 1.001)) {
        //: %1 a driver, %2 a frequency with its unit.
        out << Words::tr("The cone of %1 counts as rigid, which holds up to %2. Give its measured level in Driver Data "
                    "for what is above.")
                   .arg(word(driver, "name"), withUnit(threeDigits(rigid), QStringLiteral("Hz")));
      }
    }
  }
  return out;
}

QStringList loudspeakerNotes(const QJsonObject& results, const QString& page) {
  return messages(list(pageOf(results, page), "notes"));
}

// ---------------------------------------------------------------------------
// The box in words

NoteTable loudspeakerDrivers(const QJsonObject& box) {
  NoteTable table;
  // What every driver has alike has no column: the panel is narrow.
  const QJsonArray drivers = list(box, "drivers");
  const auto any = [&drivers](const auto& test) {
    return std::any_of(drivers.cbegin(), drivers.cend(), [&test](const QJsonValue& value) { return test(value.toObject()); });
  };
  const auto isPassive = [](const QJsonObject& driver) {
    return word(driver, "kind") == QLatin1String("passive_radiator");
  };
  const bool kinds = any(isPassive);
  const bool curves = any([](const QJsonObject& driver) {
    return driver.value(QStringLiteral("measured_level")).toBool() ||
           driver.value(QStringLiteral("measured_impedance")).toBool();
  });
  if (kinds) {
    table.columns << Words::tr("Is");
  }
  table.columns << Words::tr("Front") << Words::tr("Rear");
  if (curves) {
    table.columns << Words::tr("Measured");
  }
  for (const QJsonValue& value : drivers) {
    const QJsonObject driver = value.toObject();
    NoteTable::Line line;
    line.name = word(driver, "name");
    QStringList measured;
    if (driver.value(QStringLiteral("measured_level")).toBool()) {
      measured << Words::tr("Level");
    }
    if (driver.value(QStringLiteral("measured_impedance")).toBool()) {
      measured << Words::tr("Impedance");
    }
    if (kinds) {
      line.cells << (isPassive(driver) ? Words::tr("Radiator") : Words::tr("Driver"));
    }
    line.cells << sideText(driver.value(QStringLiteral("front"))) << sideText(driver.value(QStringLiteral("rear")));
    if (curves) {
      line.cells << (measured.isEmpty() ? QStringLiteral("–") : measured.join(QStringLiteral(", ")));
    }
    if (!driver.value(QStringLiteral("has_cone")).toBool()) {
      line.marked = true;
      line.tooltip = Words::tr("Its cone's faces are not picked: Driver Data");
    }
    table.lines.push_back(std::move(line));
  }
  return table;
}

NoteTable loudspeakerAir(const QJsonObject& box, const Units& units) {
  NoteTable table;
  const QJsonObject air = part(box, "air");
  const QJsonArray chambers = list(air, "chambers");
  for (int i = 0; i < chambers.size(); ++i) {
    // mm³ in the air's own answer.
    row(table, chambers.size() > 1 ? Words::tr("Chamber %1").arg(i + 1) : Words::tr("Air in the box"),
        shown(number(chambers.at(i).toObject(), "volume") * 1e-6, "L", units));
  }
  const QJsonArray names = list(part(box, "response"), "ports");
  const QJsonArray ports = list(air, "ports");
  for (int i = 0; i < ports.size(); ++i) {
    const QJsonObject port = ports.at(i).toObject();
    const QString name = i < names.size() ? word(names.at(i).toObject(), "name") : Words::tr("Port %1").arg(i + 1);
    row(table, name,
        Words::tr("%1 long, %2").arg(shown(number(port, "length"), "mm", units), shown(number(port, "area"), "mm²", units)));
  }
  return table;
}

NoteTable loudspeakerSuggested(const QJsonObject& box, const QString& driver, const Units& units) {
  NoteTable table;
  for (const QJsonValue& value : list(box, "suggested")) {
    const QJsonObject own = value.toObject();
    if (!driver.isEmpty() && word(own, "driver") != driver) {
      continue;
    }
    for (const QJsonValue& entry : list(own, "boxes")) {
      const QJsonObject usual = entry.toObject();
      NoteTable::Line line;
      line.name = modelMessage(word(usual, "name"));
      line.cells = {shown(number(usual, "volume"), "L", units), hertz(number(usual, "resonance"), units),
                    hertz(number(usual, "lower_limit"), units)};
      table.lines.push_back(std::move(line));
    }
    break;
  }
  if (table.lines.empty()) {
    return table;
  }
  table.columns = {Words::tr("Volume"), Words::tr("Resonance"), Words::tr("3 dB down")};
  const QJsonObject response = part(box, "response");
  if (!response.isEmpty()) {
    double volume = 0.0;
    double resonance = kNone;
    for (const QJsonValue& chamber : list(response, "chambers")) {
      volume += number(chamber.toObject(), "volume");
      if (!std::isfinite(resonance)) {
        resonance = number(chamber.toObject(), "resonance");
      }
    }
    const QJsonArray tunings = list(response, "tunings");
    if (!tunings.isEmpty()) {
      resonance = number(tunings.first().toObject(), "frequency");
    }
    NoteTable::Line line;
    line.name = Words::tr("This design");
    line.marked = true;
    line.cells = {shown(volume, "L", units), hertz(resonance, units), hertz(number(response, "lower_limit"), units)};
    table.lines.push_back(std::move(line));
  }
  return table;
}

QString loudspeakerProblem(const QJsonObject& box) { return modelMessage(word(part(box, "problem"), "text")); }

QJsonArray loudspeakerProblemPlaces(const QJsonObject& box) {
  const QJsonArray at = list(part(box, "problem"), "at");
  return at.size() == 3
             ? QJsonArray{QJsonObject{{QStringLiteral("kind"), QStringLiteral("point")}, {QStringLiteral("at"), at}}}
             : QJsonArray();
}

QString loudspeakerRemedy(const QJsonObject& box) {
  const QJsonObject problem = part(box, "problem");
  if (!list(problem, "at").isEmpty()) {
    return QStringLiteral("box"); // a leak, with its place
  }
  const QJsonArray drivers = list(box, "drivers");
  const QString text = word(problem, "text");
  QStringList played;
  bool wanting = drivers.isEmpty();
  for (const QJsonValue& value : drivers) {
    const QJsonObject driver = value.toObject();
    // The model says what a driver lacks after its name.
    wanting = wanting || !driver.value(QStringLiteral("has_cone")).toBool() ||
              text.startsWith(word(driver, "name") + QStringLiteral(": "));
    if (word(driver, "kind") != QLatin1String("passive_radiator")) {
      played << word(driver, "occurrence");
    }
  }
  if (wanting) {
    return QStringLiteral("drivers");
  }
  QStringList grouped;
  for (const QJsonValue& way : list(part(box, "values"), "ways")) {
    for (const QJsonValue& driver : list(way.toObject(), "drivers")) {
      grouped << driver.toString();
    }
  }
  played.sort();
  grouped.sort();
  return grouped.isEmpty() || grouped == played ? QStringLiteral("box") : QStringLiteral("crossover");
}

QString loudspeakerBasisNote(const QJsonObject& results) {
  if (loudspeakerPageSolved(results, QLatin1String(kOutsidePage)) ||
      !loudspeakerPageSolved(results, QLatin1String(kBoxPage))) {
    return QString();
  }
  return Words::tr("The radiation is not solved for the design as it is now, so these curves are by Box Response: the "
                   "box's edges and the drivers' places on it do not count.");
}

QString loudspeakerGroupsHint(const QJsonObject& box) {
  const QJsonArray drivers = list(box, "drivers");
  const auto played = std::count_if(drivers.begin(), drivers.end(), [](const QJsonValue& driver) {
    return word(driver.toObject(), "kind") != QLatin1String("passive_radiator");
  });
  return played < 2 || !list(part(box, "values"), "ways").isEmpty()
             ? QString()
             : Words::tr("The drivers have no driver groups yet: open Crossover and choose OK before Solve, as groups "
                         "made later need another solve.");
}

// ---------------------------------------------------------------------------
// The solve in words

QString loudspeakerEstimateText(const QJsonObject& estimate) {
  if (!estimate.value(QStringLiteral("seconds")).isDouble()) {
    return QString();
  }
  const QString memory =
      withUnit(threeDigits(estimate.value(QStringLiteral("memory")).toDouble() / 1e9), QStringLiteral("GB"));
  //: %1 a time ("12 min"), %2 a device ("CPU"), %3 a count, %4 a size ("0.3 GB").
  return Words::tr("The radiation takes about %1 on %2: up to %3 elements and %4 of memory.")
      .arg(durationText(estimate.value(QStringLiteral("seconds")).toDouble()), word(estimate, "device"),
           QString::number(estimate.value(QStringLiteral("elements")).toInt()), memory);
}

QString loudspeakerSolvingText(const QString& study, const QJsonObject& progress) {
  const QJsonObject own = part(progress, "loudspeaker");
  const QString at = word(own, "part");
  if (at.isEmpty()) {
    return QString();
  }
  if (at == QLatin1String("radiation")) {
    const QString now = QString::number(own.value(QStringLiteral("solved")).toInt());
    const QString all = QString::number(own.value(QStringLiteral("wanted")).toInt());
    const double left = number(own, "seconds_left");
    return std::isfinite(left)
               //: %1 the study, %2 of %3 frequencies are solved, %4 a time ("12 min").
               ? Words::tr("Solving %1: radiation, %2 of %3 frequencies, about %4 left").arg(study, now, all, durationText(left))
               : Words::tr("Solving %1: radiation, %2 of %3 frequencies").arg(study, now, all);
  }
  const QString percent = QString::number(qRound(100.0 * progress.value(QStringLiteral("fraction")).toDouble()));
  const char* words = at == QLatin1String("reading")            ? "Solving %1: reading the bodies, %2\u00a0%"
                      : at == QLatin1String("meshing_air")      ? "Solving %1: meshing the air inside, %2\u00a0%"
                      : at == QLatin1String("meshing_walls")    ? "Solving %1: meshing the walls, %2\u00a0%"
                      : at == QLatin1String("walls")            ? "Solving %1: how the walls move, %2\u00a0%"
                      : at == QLatin1String("meshing_outside") ? "Solving %1: meshing the outside, %2\u00a0%"
                                                                : "Solving %1: the air inside, %2\u00a0%";
  return QCoreApplication::translate("Loudspeaker", words).arg(study, percent);
}

// Named here for the catalogues: the words above are chosen at run time.
[[maybe_unused]] const char* const kSolvingWords[] = {
    QT_TRANSLATE_NOOP("Loudspeaker", "Solving %1: reading the bodies, %2\u00a0%"),
    QT_TRANSLATE_NOOP("Loudspeaker", "Solving %1: meshing the air inside, %2\u00a0%"),
    QT_TRANSLATE_NOOP("Loudspeaker", "Solving %1: meshing the walls, %2\u00a0%"),
    QT_TRANSLATE_NOOP("Loudspeaker", "Solving %1: how the walls move, %2\u00a0%"),
    QT_TRANSLATE_NOOP("Loudspeaker", "Solving %1: meshing the outside, %2\u00a0%"),
    QT_TRANSLATE_NOOP("Loudspeaker", "Solving %1: the air inside, %2\u00a0%")};

QString loudspeakerSolvedText(const QString& study, const QJsonObject& answer) {
  const QJsonObject outside = part(answer, "outside");
  if (answer.value(QStringLiteral("stopped")).toBool()) {
    return Words::tr("%1 was stopped with %2 of %3 frequencies solved: Solve goes on from there.")
        .arg(study)
        .arg(outside.value(QStringLiteral("solved")).toInt())
        .arg(outside.value(QStringLiteral("wanted")).toInt());
  }
  return Words::tr("%1 solved: Results shows the air, the walls and the radiation.").arg(study);
}

// ---------------------------------------------------------------------------
// A filter's parts

QString filterPartsText(const QJsonObject& crossover, int way, int filter) {
  QStringList out;
  for (const QJsonValue& value : list(crossover, "parts")) {
    const QJsonObject own = value.toObject();
    if (own.value(QStringLiteral("way")).toInt(-1) == way && own.value(QStringLiteral("filter")).toInt(-1) == filter) {
      out << partText(own);
    }
  }
  return out.join(QStringLiteral("; "));
}

QString driverPlace(const QStringList& drivers, const QString& place) {
  for (const QString& driver : drivers) {
    if (!driver.isEmpty() && (place == driver || place.startsWith(driver + QLatin1Char('/')))) {
      return driver;
    }
  }
  return QString();
}

QString groupAfterRemoval(const QString& group, int removed) {
  bool number = false;
  const int own = group.toInt(&number);
  if (!number || own < removed) {
    return group;
  }
  return own == removed ? QString() : QString::number(own - 1);
}

std::vector<double> partValues(const QString& typed, bool* ok) {
  std::vector<double> out;
  bool right = true;
  // Each value apart by a semicolon or by a comma with a space after it, so
  // that a comma within a number is its decimal point.
  static const QRegularExpression apart(QStringLiteral("\\s*(?:;|,\\s)\\s*"));
  static const QRegularExpression one(QStringLiteral("^([0-9]+(?:[.,][0-9]+)?|[.,][0-9]+)\\s*(?:Ω|ohm|mH|µF|uF)?$"),
                                      QRegularExpression::CaseInsensitiveOption);
  QString plain = typed;
  plain.replace(QChar(0x00a0), QLatin1Char(' '));
  for (const QString& entry : plain.split(apart, Qt::SkipEmptyParts)) {
    const QString own = entry.trimmed();
    if (own.isEmpty()) {
      continue;
    }
    const QRegularExpressionMatch match = one.match(own);
    QString digits = match.captured(1);
    const double value = digits.replace(QLatin1Char(','), QLatin1Char('.')).toDouble();
    if (!match.hasMatch() || !(value > 0.0)) {
      right = false;
      continue;
    }
    out.push_back(value);
  }
  if (ok != nullptr) {
    *ok = right;
  }
  return out;
}

QStringList anglesTyped(const QString& text) {
  static const QRegularExpression apart(QStringLiteral(",?[\\s;]+"));
  QString plain = text;
  plain.remove(QChar(0x00b0)).replace(QChar(0x2212), QLatin1Char('-'));
  QStringList out = plain.split(apart, Qt::SkipEmptyParts);
  for (QString& entry : out) {
    entry.replace(QLatin1Char(','), QLatin1Char('.'));
  }
  return out;
}

// ---------------------------------------------------------------------------
// The pictures

LoudspeakerPicture loudspeakerPicture(const QJsonObject& answer, const QJsonObject& box, bool played,
                                      const Units& units, ColorScale colors, const QJsonObject& view) {
  LoudspeakerPicture out;
  ResultsMesh& mesh = out.mesh;
  mesh.bands = std::clamp(view.value(QStringLiteral("bands")).toInt(), 0, 64);
  mesh.fixedRange = view.value(QStringLiteral("fixed")).toBool();
  mesh.rangeMin = view.value(QStringLiteral("min")).toDouble();
  mesh.rangeMax = view.value(QStringLiteral("max")).toDouble();
  mesh.study = word(answer, "study");
  mesh.rigid = true;
  mesh.colorScale = colors;
  const QString show = word(answer, "show");
  if (show == QLatin1String("chambers")) {
    mesh.fixedRange = false;
    mesh.quantity = QStringLiteral("chambers");
    mesh.oneColor = true;
    mesh.title = Words::tr("Air in the box");
    const QJsonArray chambers = list(answer, "chambers");
    for (const QJsonValue& value : chambers) {
      const QJsonObject chamber = value.toObject();
      const int first = mesh.vertices();
      const std::vector<float> own = floats(list(chamber, "points"));
      mesh.points.insert(mesh.points.end(), own.begin(), own.end());
      for (const QJsonValue& corner : list(chamber, "triangles")) {
        mesh.triangles.push_back(first + corner.toInt());
      }
      std::array<double, 3> middle{};
      for (std::size_t i = 0; i < own.size(); ++i) {
        middle[i % 3] += static_cast<double>(own[i]) * 3.0 / static_cast<double>(own.size());
      }
      FlowMark mark;
      mark.at = middle;
      mark.caption = shown(number(chamber, "volume"), "L", units);
      mesh.scene.marks.push_back(std::move(mark));
    }
    mesh.values.assign(static_cast<std::size_t>(mesh.vertices()), 0.0F);
    const QJsonArray ports = list(part(box, "air"), "ports");
    const QJsonArray names = list(part(box, "response"), "ports");
    for (int i = 0; i < ports.size(); ++i) {
      const QJsonObject port = ports.at(i).toObject();
      const FlowPoint3 mouth = placeOf(list(port, "mouth"));
      const FlowPoint3 way = placeOf(list(port, "out"));
      const double length = number(port, "length");
      FlowArrow arrow;
      arrow.to = mouth;
      for (std::size_t axis = 0; axis < 3; ++axis) {
        arrow.from[axis] = mouth[axis] - way[axis] * length;
      }
      arrow.caption = Words::tr("%1, %2").arg(i < names.size() ? word(names.at(i).toObject(), "name")
                                                          : Words::tr("Port %1").arg(i + 1),
                                         shown(length, "mm", units));
      mesh.scene.arrows.push_back(std::move(arrow));
    }
    return out;
  }
  mesh.points = floats(list(answer, "points"));
  for (const QJsonValue& corner : list(answer, "triangles")) {
    mesh.triangles.push_back(corner.toInt());
  }
  const QString frequency = withUnit(threeDigits(number(answer, "frequency")), QStringLiteral("Hz"));
  if (show == QLatin1String("walls")) {
    // Micrometres in a metric design, thousandths of an inch in an inch one.
    const double unit = units.imperial ? 0.0254 : 1e-3;
    mesh.quantity = QStringLiteral("wall_movement");
    mesh.unit = units.imperial ? QStringLiteral("mil") : QStringLiteral("µm");
    mesh.title = Words::tr("Walls' movement at %1").arg(frequency);
    mesh.values = floats(list(answer, "size"), 1.0 / unit);
    const double largest = number(answer, "largest");
    mesh.min = 0.0;
    mesh.max = largest / unit;
    mesh.rigid = false;
    // The most that moves goes a twentieth of the box.
    mesh.scale = largest > 0.0 ? extentOf(mesh.points) / 20.0 / largest : 0.0;
    const QJsonObject motion{{QStringLiteral("points"), list(answer, "points")},
                             {QStringLiteral("re"), list(answer, "real")},
                             {QStringLiteral("im"), list(answer, "imaginary")}};
    const ModeAnimation swing = ModeAnimation::phased(motion, mesh);
    if (!swing.empty()) {
      mesh = swing.frame(0.0);
    }
    if (played) {
      out.motion = swing;
    }
    return out;
  }
  const std::vector<float> re = floats(list(answer, "real"));
  const std::vector<float> im = floats(list(answer, "imaginary"));
  if (played) {
    // The pressure's peak is √2 of the root mean square the model gives.
    const double most = std::sqrt(2.0) * number(answer, "largest");
    mesh.quantity = QStringLiteral("sound_pressure");
    mesh.unit = QStringLiteral("Pa");
    mesh.title = Words::tr("Sound pressure at %1").arg(frequency);
    mesh.min = -most;
    mesh.max = most;
    mesh.fixedRange = true;
    mesh.rangeMin = -most;
    mesh.rangeMax = most;
    mesh.values.assign(re.size(), 0.0F);
    out.motion = ModeAnimation::pulsed(re, im, std::sqrt(2.0), mesh);
    if (!out.motion.empty()) {
      mesh = out.motion.frame(0.0);
    }
    return out;
  }
  mesh.quantity = QStringLiteral("sound_level");
  mesh.unit = QStringLiteral("dB");
  mesh.title = Words::tr("Sound level at %1").arg(frequency);
  mesh.max = number(answer, "largest_level");
  mesh.min = mesh.max;
  for (std::size_t i = 0; i < std::min(re.size(), im.size()); ++i) {
    const double own = levelOf(static_cast<double>(re[i]), static_cast<double>(im[i]));
    // A place without sound stands at the scale's low end.
    const double value = std::max(std::isfinite(own) ? own : mesh.max - kPictureDepth, mesh.max - kPictureDepth);
    mesh.min = std::min(mesh.min, value);
    mesh.values.push_back(static_cast<float>(value));
  }
  return out;
}

ResultsProbe loudspeakerProbe(const ResultsMesh& mesh, const QString& name, const QJsonArray& at, double reach) {
  ResultsProbe probe;
  probe.name = name;
  const FlowPoint3 place = placeOf(at);
  probe.x = static_cast<float>(place[0]);
  probe.y = static_cast<float>(place[1]);
  probe.z = static_cast<float>(place[2]);
  double best = reach;
  for (std::size_t i = 0; i + 2 < mesh.points.size() && i / 3 < mesh.values.size(); i += 3) {
    const double away = std::hypot(static_cast<double>(mesh.points[i]) - place[0],
                                   static_cast<double>(mesh.points[i + 1]) - place[1],
                                   static_cast<double>(mesh.points[i + 2]) - place[2]);
    if (away <= best) {
      best = away;
      probe.hasValue = true;
      probe.value = static_cast<double>(mesh.values[i / 3]);
    }
  }
  return probe;
}

QString loudspeakerLog(const QString& study, const QJsonObject& results) {
  const QJsonObject box = part(results, "box");
  if (box.isEmpty()) {
    return QStringLiteral("Loudspeaker results of %1: no box").arg(study);
  }
  QStringList words{QStringLiteral("%1 box").arg(word(box, "box_type"))};
  const QJsonArray tunings = list(box, "tunings");
  if (!tunings.isEmpty()) {
    words << QStringLiteral("tuning %1 Hz").arg(number(tunings.first().toObject(), "frequency"), 0, 'f', 1);
  }
  if (const double limit = number(box, "lower_limit"); std::isfinite(limit)) {
    words << QStringLiteral("3 dB down at %1 Hz").arg(limit, 0, 'f', 1);
  }
  const QJsonObject outside = part(results, "outside");
  return QStringLiteral("Loudspeaker results of %1: %2; air and walls %3; radiation %4 of %5")
      .arg(study, words.join(QStringLiteral(", ")),
           part(results, "inside").isEmpty() ? QStringLiteral("not solved") : QStringLiteral("solved"))
      .arg(outside.value(QStringLiteral("solved")).toInt())
      .arg(outside.value(QStringLiteral("wanted")).toInt());
}

} // namespace mitcad::simulate
