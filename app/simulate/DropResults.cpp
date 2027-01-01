// SPDX-License-Identifier: MIT
// A drop study in words, tables and charts (mitcad#7011): see
// DropResults.hpp.
#include "DropResults.hpp"

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <iterator>
#include <utility>

#include <QCoreApplication>
#include <QPointF>

#include "FlowStudy.hpp"

namespace mitcad::simulate {
namespace {

// Standard gravity in m/s², and the density of steel in kg/mm³, as the model
// has them (simulation::STANDARD_GRAVITY, simulation::drop::BALL_DENSITY).
constexpr double kGravity = 9.80665;
constexpr double kSteel = 7.85e-6;
constexpr double kPi = 3.14159265358979323846;
// A chart's points at most, and its curves.
constexpr std::size_t kChartPoints = 400;
constexpr std::size_t kChartCurves = 6;
// The share of the largest energy under which an energy has no curve.
constexpr double kSmallEnergy = 0.01;

QString dash() { return QString(QChar(0x2013)); }

QString inUnit(double value, const QuantityUnit& unit) { return withUnit(dropNumber(toShown(value, unit)), unit.name); }

// A number of the answer in a unit; a dash where there is none.
QString inUnit(const QJsonValue& value, const QuantityUnit& unit) {
  return value.isDouble() ? inUnit(value.toDouble(), unit) : dash();
}

// The value and the time of a largest one ({"value", "time"}).
QString valueOf(const QJsonValue& peak, const QuantityUnit& unit) {
  return inUnit(peak.toObject().value(QStringLiteral("value")), unit);
}

QString momentOf(const QJsonValue& peak) {
  const QJsonValue time = peak.toObject().value(QStringLiteral("time"));
  return time.isDouble() ? dropTimeText(time.toDouble()) : dash();
}

void addLine(NoteTable& table, const QString& name, const QStringList& cells) {
  NoteTable::Line line;
  line.name = name;
  line.cells = cells;
  table.lines.push_back(line);
}

QJsonArray bodiesOf(const QJsonObject& drop) { return drop.value(QStringLiteral("bodies")).toArray(); }

QString nameOf(const QJsonObject& body) { return body.value(QStringLiteral("name")).toString(); }

bool breaks(const QJsonObject& body) { return body.value(QStringLiteral("broken_elements")).toInt() > 0; }

bool passesTensile(const QJsonObject& body) {
  return body.value(QStringLiteral("passes_tensile_strength")).toBool();
}

bool yields(const QJsonObject& body) {
  return body.value(QStringLiteral("plastic_strain")).isObject() ||
         (body.value(QStringLiteral("elastic")).toBool() &&
          body.value(QStringLiteral("passes_yield_strength")).toBool());
}

// A curve's values, in a unit; empty when they are not one for each time.
std::vector<double> valuesOf(const QJsonValue& list, std::size_t count, double size) {
  const QJsonArray array = list.toArray();
  std::vector<double> values;
  if (static_cast<std::size_t>(array.size()) != count) {
    return values;
  }
  values.reserve(count);
  for (const QJsonValue& value : array) {
    values.push_back(value.toDouble() / size);
  }
  return values;
}

std::vector<double> curveTimes(const QJsonObject& drop) {
  std::vector<double> times;
  for (const QJsonValue& time :
       drop.value(QStringLiteral("curves")).toObject().value(QStringLiteral("times")).toArray()) {
    times.push_back(1e3 * time.toDouble());
  }
  return times;
}

double largest(const std::vector<double>& values) {
  double most = 0.0;
  for (const double value : values) {
    most = std::max(most, std::abs(value));
  }
  return most;
}

// A curve of at most kChartPoints: of each stretch of points its least and its
// largest one, in their order, so that no spike is lost.
std::vector<QPointF> curveOf(const std::vector<double>& times, const std::vector<double>& values) {
  std::vector<QPointF> points;
  const std::size_t count = std::min(times.size(), values.size());
  if (count <= kChartPoints) {
    for (std::size_t i = 0; i < count; ++i) {
      points.emplace_back(times[i], values[i]);
    }
    return points;
  }
  const std::size_t stretches = kChartPoints / 2;
  for (std::size_t s = 0; s < stretches; ++s) {
    const std::size_t from = s * count / stretches;
    const std::size_t to = (s + 1) * count / stretches;
    std::size_t least = from;
    std::size_t most = from;
    for (std::size_t i = from; i < to; ++i) {
      if (values[i] < values[least]) {
        least = i;
      }
      if (values[i] > values[most]) {
        most = i;
      }
    }
    const auto [first, second] = std::minmax(least, most);
    points.emplace_back(times[first], values[first]);
    if (second != first) {
      points.emplace_back(times[second], values[second]);
    }
  }
  return points;
}

NoteChartSeries seriesOf(const QString& name, const std::vector<double>& times, const std::vector<double>& values,
                         bool ringed) {
  NoteChartSeries series;
  series.name = name;
  series.points = curveOf(times, values);
  if (ringed && !values.empty()) {
    const auto most = std::max_element(values.begin(), values.end(),
                                       [](double a, double b) { return std::abs(a) < std::abs(b); });
    const auto at = static_cast<std::size_t>(std::distance(values.begin(), most));
    series.marks.emplace_back(times[at], values[at]);
  }
  return series;
}

QString axisTitle(const QString& name, const QString& unit) {
  //: A chart's axis: %1 a quantity, %2 its unit ("Force (N)").
  return QCoreApplication::translate("SimulationDrop", "%1 (%2)").arg(name, unit);
}

NoteChart chartOverTime(const QString& name, const QString& unit) {
  NoteChart chart;
  chart.xTitle = axisTitle(QCoreApplication::translate("SimulationDrop", "Time"), QStringLiteral("ms"));
  chart.yTitle = axisTitle(name, unit);
  return chart;
}

// The energies by their keys in the answer, in words.
std::vector<std::pair<QString, QString>> energyNames() {
  return {{QStringLiteral("motion"), QCoreApplication::translate("SimulationDrop", "Motion")},
          {QStringLiteral("elastic"), QCoreApplication::translate("SimulationDrop", "Held in the bodies")},
          {QStringLiteral("plastic"), QCoreApplication::translate("SimulationDrop", "Taken by yielding")},
          {QStringLiteral("wave_damping"), QCoreApplication::translate("SimulationDrop", "Taken by damping the waves")},
          {QStringLiteral("floor"),
           QCoreApplication::translate("SimulationDrop", "Taken by the floor and the supports")},
          {QStringLiteral("friction"), QCoreApplication::translate("SimulationDrop", "Taken by friction")},
          {QStringLiteral("contact"), QCoreApplication::translate("SimulationDrop", "Held in the contacts")},
          {QStringLiteral("gravity"), QCoreApplication::translate("SimulationDrop", "Given by gravity")},
          {QStringLiteral("missing"), QCoreApplication::translate("SimulationDrop", "Missing")}};
}

} // namespace

QuantityUnit dropEnergyUnit(const Units& units) {
  return units.imperial ? QuantityUnit{QString::fromUtf8("ft·lbf"), 1.3558179483314004}
                        : QuantityUnit{QStringLiteral("J"), 1.0};
}

QuantityUnit dropSpeedUnit(const Units& units) { return flowUnit(QStringLiteral("m/s"), units); }

double impactSpeed(double height) { return height > 0.0 ? std::sqrt(2.0 * kGravity * height * 1e-3) : 0.0; }

double steelBallDiameter(double mass) { return mass > 0.0 ? std::cbrt(6.0 * mass / (kPi * kSteel)) : 0.0; }

QString dropNumber(double value) {
  return std::abs(value) >= 999.5 ? QString::number(std::round(value), 'f', 0) : QString::number(value, 'g', 3);
}

QString dropTimeText(double seconds) { return withUnit(dropNumber(1e3 * seconds), QStringLiteral("ms")); }

QString dropMomentText(double seconds, double end) {
  //: %1 a moment without its unit, %2 the end with it: "0.42 of 1.3 ms".
  return QCoreApplication::translate("SimulationDrop", "%1 of %2").arg(dropNumber(1e3 * seconds), dropTimeText(end));
}

QString dropEstimateText(const QJsonObject& solve) {
  const QJsonValue seconds = solve.value(QStringLiteral("seconds"));
  if (!seconds.isDouble()) {
    return QString();
  }
  const QString end = dropTimeText(solve.value(QStringLiteral("end")).toDouble());
  const QString steps = QString::number(std::round(solve.value(QStringLiteral("steps")).toDouble()), 'f', 0);
  // Under a second durationText has words, not a value with its unit: a
  // sentence of its own.
  if (seconds.toDouble() < 1.0) {
    //: %1 the time of the impact that is solved ("1.3 ms"), %2 a number of steps.
    return QCoreApplication::translate("SimulationDrop",
                                       "Solving takes less than a second: %1 of the impact in %2 steps.")
        .arg(end, steps);
  }
  if (solve.value(QStringLiteral("automatic")).toBool()) {
    //: %1 a time of the clock ("12 min"), %2 the longest time solved ("1.3 ms"), %3 a number of steps.
    return QCoreApplication::translate("SimulationDrop",
                                       "Solving takes up to about %1, less when the impact is over sooner: "
                                       "%2 of the impact in %3 steps.")
        .arg(durationText(seconds.toDouble()), end, steps);
  }
  //: %1 a time of the clock ("12 min"), %2 the time of the impact that is solved ("1.3 ms"), %3 a number of steps.
  return QCoreApplication::translate("SimulationDrop", "Solving takes about %1: %2 of the impact in %3 steps.")
      .arg(durationText(seconds.toDouble()), end, steps);
}

QString dropSolvingText(const QString& study, double fraction, double elapsed, double estimate, bool automatic) {
  const double done = std::clamp(fraction, 0.0, 1.0);
  const QString percent = QString::number(static_cast<int>(std::floor(100.0 * done)));
  double left = estimate > 0.0 ? estimate * (1.0 - done) : -1.0;
  if (elapsed >= 2.0 && done >= 0.02) {
    left = elapsed * (1.0 - done) / done;
  }
  if (left < 0.0) {
    //: %1 the study, %2 the percent of the solve done.
    return QCoreApplication::translate("SimulationDrop", "Solving %1: %2%").arg(study, percent);
  }
  if (left < 1.0) {
    //: %1 the study, %2 the percent of the solve done.
    return QCoreApplication::translate("SimulationDrop", "Solving %1: %2%, less than a second left")
        .arg(study, percent);
  }
  if (automatic) {
    // Both ways the time left is until the planned end.
    //: %1 the study, %2 the percent of the solve done, %3 a time with its unit ("3 min").
    return QCoreApplication::translate("SimulationDrop", "Solving %1: %2%, up to about %3 left")
        .arg(study, percent, durationText(left));
  }
  //: %1 the study, %2 the percent of the solve done, %3 a time with its unit ("3 min").
  return QCoreApplication::translate("SimulationDrop", "Solving %1: %2%, about %3 left")
      .arg(study, percent, durationText(left));
}

bool dropDamages(const QJsonObject& drop) {
  const QJsonArray bodies = bodiesOf(drop);
  return std::any_of(bodies.begin(), bodies.end(), [](const QJsonValue& value) {
    const QJsonObject body = value.toObject();
    return breaks(body) || passesTensile(body) || yields(body);
  });
}

QString dropVerdict(const QJsonObject& drop, const Units& units) {
  const QJsonObject highest = drop.value(QStringLiteral("highest_stress")).toObject();
  if (!highest.value(QStringLiteral("value")).isDouble()) {
    return QString();
  }
  if (!(highest.value(QStringLiteral("value")).toDouble() > 0.0)) {
    return QCoreApplication::translate("SimulationDrop", "The bodies are not stressed.");
  }
  QStringList sentences;
  //: %1 a stress, %2 a body, %3 a time: "The highest stress is 52.3 MPa in Body1, after 0.42 ms."
  sentences << QCoreApplication::translate("SimulationDrop", "The highest stress is %1 in %2, after %3.")
                   .arg(valueOf(highest, units.stress), highest.value(QStringLiteral("body")).toString(),
                        momentOf(highest));
  QStringList broken;
  QStringList torn;
  bool allKnown = true;
  for (const QJsonValue& value : bodiesOf(drop)) {
    const QJsonObject body = value.toObject();
    const QString name = nameOf(body);
    if (breaks(body)) {
      broken << name;
    } else if (passesTensile(body)) {
      torn << name;
    } else if (yields(body)) {
      const QJsonValue by = body.value(QStringLiteral("yielded_by"));
      if (by.isDouble()) {
        //: %1 a body, %2 a time ("0.3 ms").
        sentences << QCoreApplication::translate("SimulationDrop", "%1 has yielded by %2.")
                         .arg(name, dropTimeText(by.toDouble()));
      } else {
        sentences << QCoreApplication::translate("SimulationDrop", "%1 passes its yield strength.").arg(name);
      }
    }
    allKnown = allKnown && body.value(QStringLiteral("yield_strength")).isDouble();
  }
  if (!torn.isEmpty()) {
    sentences.insert(1, QCoreApplication::translate("SimulationDrop", "The stress passes the tensile strength of %1.")
                            .arg(torn.join(QStringLiteral(", "))));
  }
  if (!broken.isEmpty()) {
    sentences.insert(1, QCoreApplication::translate("SimulationDrop", "Broken: %1.")
                            .arg(broken.join(QStringLiteral(", "))));
  }
  if (sentences.size() == 1 && allKnown) {
    sentences << QCoreApplication::translate("SimulationDrop", "No body passes its yield strength.");
  }
  return sentences.join(QLatin1Char(' '));
}

NoteTable dropNumbers(const QJsonObject& drop, const Units& units) {
  NoteTable table;
  if (drop.isEmpty()) {
    return table;
  }
  table.columns << QCoreApplication::translate("SimulationDrop", "Largest")
                << QCoreApplication::translate("SimulationDrop", "After");
  const auto add = [&table, &drop](const char* key, const QString& name, const QuantityUnit& unit) {
    const QJsonValue peak = drop.value(QLatin1String(key));
    if (peak.isObject()) {
      addLine(table, name, {valueOf(peak, unit), momentOf(peak)});
    }
  };
  add("floor_force", QCoreApplication::translate("SimulationDrop", "Force on the floor"), units.force);
  add("ball_force", QCoreApplication::translate("SimulationDrop", "Force on the ball"), units.force);
  add("largest_displacement", QCoreApplication::translate("SimulationDrop", "Displacement"), units.length);
  return table;
}

NoteTable dropBodies(const QJsonObject& drop, const Units& units) {
  NoteTable table;
  const QJsonArray bodies = bodiesOf(drop);
  if (bodies.isEmpty()) {
    return table;
  }
  // A line for each value, a column for each body.
  const auto add = [&table, &bodies](const QString& name, const auto& cell) {
    QStringList cells;
    for (const QJsonValue& body : bodies) {
      cells << cell(body.toObject());
    }
    addLine(table, name, cells);
  };
  for (const QJsonValue& body : bodies) {
    table.columns << nameOf(body.toObject());
  }
  const QuantityUnit percent{QStringLiteral("%"), 0.01};
  const QuantityUnit gravities{QStringLiteral("g"), 1.0};
  add(QCoreApplication::translate("SimulationDrop", "Highest stress"),
      [&units](const QJsonObject& body) {
        return valueOf(body.value(QStringLiteral("highest_stress")), units.stress);
      });
  add(QCoreApplication::translate("SimulationDrop", "Highest stress after"),
      [](const QJsonObject& body) { return momentOf(body.value(QStringLiteral("highest_stress"))); });
  add(QCoreApplication::translate("SimulationDrop", "Yield strength"),
      [&units](const QJsonObject& body) { return inUnit(body.value(QStringLiteral("yield_strength")), units.stress); });
  add(QCoreApplication::translate("SimulationDrop", "Tensile strength"), [&units](const QJsonObject& body) {
    return inUnit(body.value(QStringLiteral("tensile_strength")), units.stress);
  });
  const bool yielded = std::any_of(bodies.begin(), bodies.end(), [](const QJsonValue& body) {
    return body.toObject().value(QStringLiteral("plastic_strain")).isObject();
  });
  if (yielded) {
    add(QCoreApplication::translate("SimulationDrop", "Yielded by"), [](const QJsonObject& body) {
      const QJsonValue by = body.value(QStringLiteral("yielded_by"));
      return by.isDouble() ? dropTimeText(by.toDouble()) : dash();
    });
    add(QCoreApplication::translate("SimulationDrop", "Plastic strain"),
        [&percent](const QJsonObject& body) { return valueOf(body.value(QStringLiteral("plastic_strain")), percent); });
    add(QCoreApplication::translate("SimulationDrop", "Permanent deformation"), [&units](const QJsonObject& body) {
      return valueOf(body.value(QStringLiteral("permanent_displacement")), units.length);
    });
  }
  const bool broken = std::any_of(bodies.begin(), bodies.end(),
                                  [](const QJsonValue& body) { return breaks(body.toObject()); });
  if (broken) {
    add(QCoreApplication::translate("SimulationDrop", "Broken elements"), [](const QJsonObject& body) {
      return QString::number(body.value(QStringLiteral("broken_elements")).toInt());
    });
  }
  add(QCoreApplication::translate("SimulationDrop", "Deceleration"), [&gravities](const QJsonObject& body) {
    return valueOf(body.value(QStringLiteral("deceleration")), gravities);
  });
  add(QCoreApplication::translate("SimulationDrop", "Deceleration after"),
      [](const QJsonObject& body) { return momentOf(body.value(QStringLiteral("deceleration"))); });
  return table;
}

QString dropAddedMass(const QJsonObject& drop, const Units& units) {
  const double added = drop.value(QStringLiteral("added_mass")).toDouble();
  const double mass = drop.value(QStringLiteral("mass")).toDouble();
  if (!(added > 0.0) || !(mass > 0.0)) {
    return QString();
  }
  //: %1 and %3 masses with their unit, %2 a share ("0.6 %").
  return QCoreApplication::translate("SimulationDrop", "Mass scaling added %1, %2 of the bodies' own %3.")
      .arg(inUnit(added, units.mass), withUnit(dropNumber(100.0 * added / mass), QStringLiteral("%")),
           inUnit(mass, units.mass));
}

NoteChart dropForceChart(const QJsonObject& drop, const Units& units) {
  const std::vector<double> times = curveTimes(drop);
  const QJsonObject curves = drop.value(QStringLiteral("curves")).toObject();
  NoteChart chart = chartOverTime(QCoreApplication::translate("SimulationDrop", "Force"), units.force.name);
  // The wide and solid curve is the last: the floor's in a fall, the ball's
  // in a knock.
  const bool knock = drop.value(QStringLiteral("ball_force")).isObject();
  std::vector<std::pair<const char*, QString>> shown = {
      {"support_force", QCoreApplication::translate("SimulationDrop", "Supports")},
      {"ball_force", QCoreApplication::translate("SimulationDrop", "Ball")},
      {"floor_force", QCoreApplication::translate("SimulationDrop", "Floor")}};
  if (knock) {
    std::swap(shown[1], shown[2]);
  }
  for (const auto& [key, name] : shown) {
    const std::vector<double> values = valuesOf(curves.value(QLatin1String(key)), times.size(), units.force.size);
    if (largest(values) > 0.0) {
      chart.series.push_back(seriesOf(name, times, values, true));
    }
  }
  return chart;
}

NoteChart dropDecelerationChart(const QJsonObject& drop) {
  const std::vector<double> times = curveTimes(drop);
  const QJsonArray bodies =
      drop.value(QStringLiteral("curves")).toObject().value(QStringLiteral("decelerations")).toArray();
  NoteChart chart = chartOverTime(QCoreApplication::translate("SimulationDrop", "Deceleration"), QStringLiteral("g"));
  struct Curve {
    QString name;
    std::vector<double> values;
    double most = 0.0;
  };
  std::vector<Curve> found;
  for (const QJsonValue& value : bodies) {
    const QJsonObject body = value.toObject();
    Curve curve{nameOf(body), valuesOf(body.value(QStringLiteral("values")), times.size(), 1.0), 0.0};
    curve.most = largest(curve.values);
    if (curve.most > 0.0) {
      found.push_back(std::move(curve));
    }
  }
  // The hardest stopped last, wide and solid; of many bodies those stopped
  // hardest.
  std::stable_sort(found.begin(), found.end(), [](const Curve& a, const Curve& b) { return a.most < b.most; });
  if (found.size() > kChartCurves) {
    found.erase(found.begin(), found.end() - static_cast<std::ptrdiff_t>(kChartCurves));
  }
  for (const Curve& curve : found) {
    chart.series.push_back(seriesOf(bodies.size() > 1 ? curve.name : QString(), times, curve.values, true));
  }
  return chart;
}

NoteTable dropEnergies(const QJsonObject& drop, const Units& units) {
  NoteTable table;
  const QJsonObject energies = drop.value(QStringLiteral("energies")).toObject();
  if (energies.isEmpty()) {
    return table;
  }
  const QuantityUnit unit = dropEnergyUnit(units);
  table.columns << QCoreApplication::translate("SimulationDrop", "At the End");
  for (const auto& [key, name] : energyNames()) {
    addLine(table, name, {inUnit(energies.value(key), unit)});
  }
  return table;
}

NoteChart dropEnergyChart(const QJsonObject& drop, const Units& units) {
  const std::vector<double> times = curveTimes(drop);
  const QJsonObject energies =
      drop.value(QStringLiteral("curves")).toObject().value(QStringLiteral("energies")).toObject();
  const QuantityUnit unit = dropEnergyUnit(units);
  NoteChart chart = chartOverTime(QCoreApplication::translate("SimulationDrop", "Energy"), unit.name);
  struct Curve {
    QString name;
    std::vector<double> values;
    double most = 0.0;
  };
  std::vector<Curve> found;
  double all = 0.0;
  for (const auto& [key, name] : energyNames()) {
    Curve curve{name, valuesOf(energies.value(key), times.size(), unit.size), 0.0};
    curve.most = largest(curve.values);
    all = std::max(all, curve.most);
    found.push_back(std::move(curve));
  }
  std::stable_sort(found.begin(), found.end(), [](const Curve& a, const Curve& b) { return a.most < b.most; });
  if (found.size() > kChartCurves) {
    found.erase(found.begin(), found.end() - static_cast<std::ptrdiff_t>(kChartCurves));
  }
  for (const Curve& curve : found) {
    if (curve.most > kSmallEnergy * all) {
      chart.series.push_back(seriesOf(curve.name, times, curve.values, false));
    }
  }
  return chart;
}

QString dropEnergySummary(const QJsonObject& drop) {
  const QJsonValue error = drop.value(QStringLiteral("energy_error"));
  return error.isDouble() ? QCoreApplication::translate("SimulationDrop", "at most %1 missing")
                                .arg(withUnit(dropNumber(100.0 * error.toDouble()), QStringLiteral("%")))
                          : QString();
}

std::vector<double> dropTimes(const QJsonObject& drop) {
  std::vector<double> times;
  for (const QJsonValue& time : drop.value(QStringLiteral("times")).toArray()) {
    times.push_back(time.toDouble());
  }
  return times;
}

int nearestDropTime(const std::vector<double>& times, double time) {
  std::size_t nearest = 0;
  for (std::size_t i = 1; i < times.size(); ++i) {
    if (std::abs(times[i] - time) < std::abs(times[nearest] - time)) {
      nearest = i;
    }
  }
  return static_cast<int>(nearest);
}

} // namespace mitcad::simulate
