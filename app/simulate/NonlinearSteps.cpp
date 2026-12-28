// SPDX-License-Identifier: MIT
// Nonlinear results in the Simulate workspace (mitcad#3279): see NonlinearSteps.hpp.
#include "NonlinearSteps.hpp"

#include <algorithm>
#include <cmath>
#include <utility>

#include <QCoreApplication>
#include <QJsonValue>

namespace mitcad::simulate {

QString percentText(double factor) {
  const double value = std::round(factor * 10000.0) / 100.0;
  return withUnit(QString::number(value, 'g', 6), QStringLiteral("%"));
}

QString stepLabel(const QJsonObject& step) {
  const QString name = step.value(QStringLiteral("name")).toString();
  if (name.isEmpty()) {
    return QString();
  }
  return QCoreApplication::translate("SimulationSteps", "%1: %2")
      .arg(name, percentText(step.value(QStringLiteral("factor")).toDouble()));
}

namespace {

QString residualsText(const QJsonArray& residuals) {
  QStringList values;
  for (const QJsonValue& value : residuals) {
    // A residual that grew without bound comes as null.
    values << (value.isDouble() ? QString::number(value.toDouble(), 'g', 3) : QStringLiteral("∞"));
  }
  return values.join(QStringLiteral(", "));
}

} // namespace

QStringList convergenceLines(const QJsonObject& nonlinear) {
  QStringList lines;
  for (const QJsonValue& value : nonlinear.value(QStringLiteral("history")).toArray()) {
    const QJsonObject increment = value.toObject();
    const QJsonArray residuals = increment.value(QStringLiteral("residuals")).toArray();
    const QString from = percentText(increment.value(QStringLiteral("from")).toDouble());
    const QString to = percentText(increment.value(QStringLiteral("to")).toDouble());
    // The first residual is the one before any correction.
    const int iterations = std::max(0, static_cast<int>(residuals.size()) - 1);
    if (increment.value(QStringLiteral("converged")).toBool()) {
      lines << QCoreApplication::translate("SimulationSteps", "%1 to %2: %n iteration(s), residuals %3", nullptr,
                                           iterations)
                   .arg(from, to, residualsText(residuals));
    } else {
      const QString failed = QCoreApplication::translate("SimulationSteps", "%1 to %2: did not converge, residuals %3")
                                 .arg(from, to, residualsText(residuals));
      const QString reason = increment.value(QStringLiteral("reason")).toString();
      if (reason.isEmpty()) {
        lines << failed;
      } else if (increment.value(QStringLiteral("halved")).toBool()) {
        //: %1 the load step that did not converge, tried again at half its size; %2 why it did not.
        lines << QCoreApplication::translate("SimulationSteps", "%1; halved: %2").arg(failed, reason);
      } else {
        //: %1 the load step that did not converge, after which the solve stopped; %2 why it did not.
        lines << QCoreApplication::translate("SimulationSteps", "%1; stopped: %2").arg(failed, reason);
      }
    }
  }
  return lines;
}

QStringList curveLines(const QJsonArray& curve, const QuantityUnit& length) {
  QStringList lines;
  for (const QJsonValue& value : curve) {
    const QJsonObject point = value.toObject();
    const double size = toShown(point.value(QStringLiteral("magnitude")).toDouble(), length);
    lines << QCoreApplication::translate("SimulationSteps", "%1: %2")
                 .arg(percentText(point.value(QStringLiteral("factor")).toDouble()),
                      withUnit(QString::number(size, 'g', 4), length.name));
  }
  return lines;
}

NoteChart curveChart(const QJsonArray& curve, const QuantityUnit& length) {
  NoteChart chart;
  if (curve.isEmpty()) {
    return chart;
  }
  chart.xTitle = QCoreApplication::translate("SimulationSteps", "Displacement (%1)").arg(length.name);
  chart.yTitle = QCoreApplication::translate("SimulationSteps", "Load (%)");
  chart.points.emplace_back(0.0, 0.0);
  for (const QJsonValue& value : curve) {
    const QJsonObject point = value.toObject();
    chart.points.emplace_back(toShown(point.value(QStringLiteral("magnitude")).toDouble(), length),
                              100.0 * point.value(QStringLiteral("factor")).toDouble());
  }
  return chart;
}

QString firstRubberQuantity(const QJsonObject& results) {
  const QJsonArray steps =
      results.value(QStringLiteral("nonlinear")).toObject().value(QStringLiteral("steps")).toArray();
  if (steps.isEmpty() || !steps.last().toObject().value(QStringLiteral("max_stretch")).isObject()) {
    return QString();
  }
  const QJsonArray cases = results.value(QStringLiteral("cases")).toArray();
  const bool contacts =
      !cases.isEmpty() && !cases.last().toObject().value(QStringLiteral("contacts")).toArray().isEmpty();
  return contacts ? QStringLiteral("contact_pressure") : QStringLiteral("stretch");
}

QString stretchLine(const QJsonObject& nonlinear, const QString& step) {
  for (const QJsonValue& value : nonlinear.value(QStringLiteral("steps")).toArray()) {
    const QJsonObject entry = value.toObject();
    const QJsonObject largest = entry.value(QStringLiteral("max_stretch")).toObject();
    if (largest.isEmpty() || entry.value(QStringLiteral("name")).toString() != step) {
      continue;
    }
    //: %1 how many times its length the rubber is stretched, %2 the body.
    return QCoreApplication::translate("SimulationSteps", "Largest stretch %1 in %2 (1 is the undeformed length)")
        .arg(QString::number(largest.value(QStringLiteral("value")).toDouble(), 'g', 4),
             largest.value(QStringLiteral("body")).toString());
  }
  return QString();
}

namespace {

// A number with four significant digits, never as a power of ten, without
// trailing zeros: "1.27", "104.6", "0.00787", "12346".
QString fourDigits(double value) {
  int decimals = 0;
  if (value != 0.0 && std::isfinite(value)) {
    decimals = std::clamp(3 - static_cast<int>(std::floor(std::log10(std::abs(value)))), 0, 6);
  }
  QString text = localNumber(value, decimals);
  if (decimals > 0) {
    while (text.endsWith(QLatin1Char('0'))) {
      text.chop(1);
    }
    if (!text.isEmpty() && !text.back().isDigit()) {
      text.chop(1); // the separator
    }
  }
  return text;
}

// The supports with points in the results' `nonlinear` part.
std::vector<QJsonObject> squeezes(const QJsonObject& nonlinear) {
  std::vector<QJsonObject> supports;
  for (const QJsonValue& value : nonlinear.value(QStringLiteral("squeeze")).toArray()) {
    const QJsonObject support = value.toObject();
    if (!support.value(QStringLiteral("points")).toArray().isEmpty()) {
      supports.push_back(support);
    }
  }
  return supports;
}

} // namespace

QString squeezeSupport(const QJsonObject& nonlinear) {
  const std::vector<QJsonObject> supports = squeezes(nonlinear);
  return supports.size() == 1 ? supports.front().value(QStringLiteral("support")).toString() : QString();
}

NoteTable squeezeTable(const QJsonObject& nonlinear, const QuantityUnit& length, const QuantityUnit& force) {
  NoteTable table;
  const std::vector<QJsonObject> supports = squeezes(nonlinear);
  if (supports.empty()) {
    return table;
  }
  table.decimalAxis = true;
  table.columns = {QCoreApplication::translate("SimulationSteps", "Movement (%1)").arg(length.name),
                   QCoreApplication::translate("SimulationSteps", "Force (%1)").arg(force.name)};
  for (const QJsonObject& support : supports) {
    const QJsonArray points = support.value(QStringLiteral("points")).toArray();
    for (const QJsonValue& place : points) {
      const QJsonObject point = place.toObject();
      const QString step = point.value(QStringLiteral("step")).toString();
      NoteTable::Line line;
      line.name = supports.size() == 1 ? step
                                       : QCoreApplication::translate("SimulationSteps", "%1: %2")
                                             .arg(support.value(QStringLiteral("support")).toString(), step);
      line.cells = {fourDigits(toShown(point.value(QStringLiteral("distance")).toDouble(), length)),
                    fourDigits(toShown(point.value(QStringLiteral("force")).toDouble(), force))};
      table.lines.push_back(std::move(line));
    }
  }
  return table;
}

NoteChart squeezeChart(const QJsonObject& nonlinear, const QuantityUnit& length, const QuantityUnit& force) {
  NoteChart chart;
  for (const QJsonValue& value : nonlinear.value(QStringLiteral("squeeze")).toArray()) {
    const QJsonObject support = value.toObject();
    const QJsonArray points = support.value(QStringLiteral("points")).toArray();
    if (points.isEmpty()) {
      continue;
    }
    NoteChartSeries line;
    line.name = support.value(QStringLiteral("support")).toString();
    line.points.emplace_back(0.0, 0.0);
    for (const QJsonValue& place : points) {
      const QJsonObject point = place.toObject();
      line.points.emplace_back(toShown(point.value(QStringLiteral("distance")).toDouble(), length),
                               toShown(point.value(QStringLiteral("force")).toDouble(), force));
    }
    chart.series.push_back(std::move(line));
  }
  if (chart.series.empty()) {
    return chart;
  }
  chart.xTitle = QCoreApplication::translate("SimulationSteps", "Movement (%1)").arg(length.name);
  chart.yTitle = QCoreApplication::translate("SimulationSteps", "Force (%1)").arg(force.name);
  // One support: its points marked, as the load–displacement curve's; its
  // name stands over the table.
  if (chart.series.size() == 1) {
    chart.points = std::move(chart.series.front().points);
    chart.series.clear();
  }
  return chart;
}

QStringList strengthLines(const QJsonObject& resultsCase, const QuantityUnit& stress, bool largeDisplacements) {
  QStringList lines;
  const QJsonObject largest = resultsCase.value(QStringLiteral("max_von_mises")).toObject();
  const QJsonValue strength = largest.value(QStringLiteral("tensile_strength"));
  const double value = largest.value(QStringLiteral("value")).toDouble();
  if (strength.isDouble() && strength.toDouble() > 0.0) {
    const auto shown = [&stress](double model) {
      return withUnit(QString::number(toShown(model, stress), 'g', 4), stress.name);
    };
    //: %1 the stress and %3 the strength with their unit ("264.7 MPa"), %2 their ratio with its percent sign ("66.2 %").
    lines << QCoreApplication::translate("SimulationSteps",
                                         "Largest von Mises stress %1: %2 of the tensile strength there (%3)")
                 .arg(shown(value),
                      withUnit(QString::number(100.0 * value / strength.toDouble(), 'f', 1), QStringLiteral("%")),
                      shown(strength.toDouble()));
    // Considère: at the largest pull the true stress is over the tensile
    // strength, which is on the first section.
    if (largeDisplacements && value > strength.toDouble()) {
      lines << QCoreApplication::translate("SimulationSteps",
                                           "A ductile metal can pass 100 % before it breaks, as its section gets smaller.");
    }
  }
  const QJsonValue factor = resultsCase.value(QStringLiteral("min_tensile_factor")).toObject().value(QStringLiteral("value"));
  if (factor.isDouble()) {
    lines << QCoreApplication::translate("SimulationSteps", "Lowest tensile strength over the stress: %1")
                 .arg(QString::number(factor.toDouble(), 'g', 3));
  }
  return lines;
}

namespace {

// A share in % for the status line: two decimals, or as many as the first
// digit of a smaller one needs; cut, not rounded, so that 100 is all of it.
QString shareText(double share) {
  const double percent = share * 100.0;
  int decimals = 2;
  double scale = 100.0;
  while (percent > 0.0 && percent * scale < 1.0 && decimals < 9) {
    ++decimals;
    scale *= 10.0;
  }
  QString text = QString::number(std::floor(percent * scale + 1e-6) / scale, 'f', decimals);
  while (text.endsWith(QLatin1Char('0'))) {
    text.chop(1);
  }
  if (text.endsWith(QLatin1Char('.'))) {
    text.chop(1);
  }
  return text;
}

} // namespace

QString loopSolvingText(const QString& study, const QJsonObject& progress) {
  const auto count = [](const QJsonObject& part, QLatin1String key) { return QString::number(part.value(key).toInt()); };
  const QJsonObject load = progress.value(QStringLiteral("nonlinear")).toObject();
  if (!load.isEmpty()) {
    const int halvings = load.value(QStringLiteral("halvings")).toInt();
    const QString sentence =
        halvings == 0
            //: %1 the study, %2 of %3 the load steps, %4 the share of the load carried, %5 of %6 the iterations
            //: within the step.
            ? QCoreApplication::translate("SimulationSteps",
                                          "Solving %1: step %2 of %3, %4% of the load, iteration %5 of %6")
            //: %1 the study, %2 of %3 the load steps, %4 the share of the load carried, %5 of %6 the iterations
            //: within the step, %n how many times the load step was halved.
            : QCoreApplication::translate(
                  "SimulationSteps",
                  "Solving %1: step %2 of %3, %4% of the load, iteration %5 of %6, halved %n time(s)", nullptr,
                  halvings);
    return sentence.arg(study, count(load, QLatin1String("step")), count(load, QLatin1String("steps")),
                        shareText(load.value(QStringLiteral("reached")).toDouble()),
                        count(load, QLatin1String("iteration")), count(load, QLatin1String("max_iterations")));
  }
  const QJsonObject contact = progress.value(QStringLiteral("contact")).toObject();
  if (!contact.isEmpty()) {
    const QString name = contact.value(QStringLiteral("load_case")).toString();
    const QString step = count(contact, QLatin1String("step"));
    const QString steps = count(contact, QLatin1String("steps"));
    const QString iteration = count(contact, QLatin1String("iteration"));
    if (name.isEmpty()) {
      //: %1 the study, %2 of %3 the steps in which the bolts are tightened.
      return QCoreApplication::translate("SimulationSteps", "Solving %1: Bolt preload, step %2 of %3, iteration %4")
          .arg(study, step, steps, iteration);
    }
    //: %1 the study, %2 the load case, %3 of %4 its steps.
    return QCoreApplication::translate("SimulationSteps", "Solving %1: %2, step %3 of %4, iteration %5")
        .arg(study, name, step, steps, iteration);
  }
  const QJsonObject radiation = progress.value(QStringLiteral("radiation")).toObject();
  if (!radiation.isEmpty()) {
    //: %1 the study, %2 of %3 the iterations.
    return QCoreApplication::translate("SimulationSteps", "Solving %1: iteration %2 of %3")
        .arg(study, count(radiation, QLatin1String("iteration")), count(radiation, QLatin1String("max_iterations")));
  }
  return QString();
}

QString incrementLog(const QString& study, qsizetype number, const QJsonObject& increment) {
  const auto percent = [&increment](QLatin1String key) {
    return QString::number(increment.value(key).toDouble() * 100.0, 'g', 6);
  };
  const QString line = QStringLiteral("Simulation increment %1 of %2: %3 % to %4 %: ")
                           .arg(QString::number(number), study, percent(QLatin1String("from")),
                                percent(QLatin1String("to")));
  const int iterations = increment.value(QStringLiteral("iterations")).toInt();
  if (increment.value(QStringLiteral("converged")).toBool()) {
    return line + QStringLiteral("converged in %1 iteration(s)").arg(iterations);
  }
  return line + QStringLiteral("not converged after %1 iteration(s) (%2), %3")
                    .arg(QString::number(iterations), increment.value(QStringLiteral("reason")).toString(),
                         increment.value(QStringLiteral("halved")).toBool() ? QStringLiteral("halved")
                                                                            : QStringLiteral("stopped"));
}

QString stepsLog(const QString& study, const QJsonObject& nonlinear) {
  const QJsonArray steps = nonlinear.value(QStringLiteral("steps")).toArray();
  const double last = steps.isEmpty() ? 0.0 : steps.last().toObject().value(QStringLiteral("factor")).toDouble();
  const QString reached = QStringLiteral("Simulation steps of %1: %2 kept to %3 %")
                              .arg(study)
                              .arg(steps.size())
                              .arg(QString::number(std::round(last * 10000.0) / 100.0, 'g', 6));
  const QString stopped = nonlinear.value(QStringLiteral("stopped")).toString();
  return stopped.isEmpty() ? reached + QStringLiteral(", completed") : reached + QStringLiteral(", stopped: ") + stopped;
}

StepAnimation::StepAnimation(std::vector<ResultsMesh> steps) {
  if (steps.size() < 2 ||
      std::any_of(steps.begin(), steps.end(), [](const ResultsMesh& mesh) { return mesh.empty(); })) {
    return;
  }
  double low = steps.front().min;
  double high = steps.front().max;
  for (const ResultsMesh& mesh : steps) {
    low = std::min(low, mesh.min);
    high = std::max(high, mesh.max);
  }
  for (ResultsMesh& mesh : steps) {
    mesh.min = low;
    mesh.max = high;
  }
  m_steps = std::move(steps);
}

const ResultsMesh& StepAnimation::frame(int tick) const {
  static const ResultsMesh none;
  if (m_steps.empty()) {
    return none;
  }
  // Each step kHold ticks, the last one 2 kHold.
  const int cycle = (count() + 1) * kHold;
  const int at = ((tick % cycle) + cycle) % cycle;
  const int index = std::min(at / kHold, count() - 1);
  return m_steps[static_cast<size_t>(index)];
}

QString StepAnimation::log() const {
  if (m_steps.empty()) {
    return QStringLiteral("Simulation step animation: none");
  }
  return QStringLiteral("Simulation step animation: %1, %2 steps").arg(m_steps.front().study).arg(count());
}

} // namespace mitcad::simulate
