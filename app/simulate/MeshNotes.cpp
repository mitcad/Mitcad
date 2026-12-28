// SPDX-License-Identifier: MIT
// The mesh's and the refinement's notes in the Results panel: see
// MeshNotes.hpp.
#include "MeshNotes.hpp"

#include "../framework/ModelMessages.hpp"

#include <QCoreApplication>
#include <QJsonArray>
#include <QJsonValue>

namespace mitcad::simulate {

namespace {

// Elements round a place that are larger than this share of what they were
// did not become finer there (the refinement makes them 0.7 as large).
constexpr double kStayed = 0.84;

// A smaller share left than this is not worth a line.
constexpr double kLeastLeft = 0.0005;

QString lines(const QJsonValue& messages) {
  QStringList shown;
  for (const QJsonValue& message : messages.toArray()) {
    shown << modelMessage(message.toString());
  }
  return shown.join(QLatin1Char('\n'));
}

} // namespace

QString convergenceNote(const QJsonObject& history, const Units& units) {
  const bool length = history.value(QStringLiteral("watch")).toString() == QStringLiteral("max_displacement");
  const QuantityUnit& unit = length ? units.length : units.stress;
  QStringList note;
  const QJsonArray steps = history.value(QStringLiteral("steps")).toArray();
  for (const QJsonValue& value : steps) {
    const QJsonObject step = value.toObject();
    const int elements = step.value(QStringLiteral("elements")).toInt();
    const QString shown =
        withUnit(QString::number(toShown(step.value(QStringLiteral("value")).toDouble(), unit), 'g', 4), unit.name);
    const QJsonValue change = step.value(QStringLiteral("change"));
    if (change.isDouble()) {
      //: %1 the watched value with its unit ("61.8 MPa"), %2 its change with its percent sign ("1.2 %").
      note << QCoreApplication::translate("SimulationMesh", "%n element(s): %1, changed %2", nullptr, elements)
                  .arg(shown, withUnit(QString::number(100.0 * change.toDouble(), 'f', 1), QStringLiteral("%")));
    } else {
      //: %1 the watched value with its unit ("61.8 MPa").
      note << QCoreApplication::translate("SimulationMesh", "%n element(s): %1", nullptr, elements).arg(shown);
    }
  }
  const QString tolerance = withUnit(
      QString::number(100.0 * history.value(QStringLiteral("tolerance")).toDouble(), 'g', 3), QStringLiteral("%"));
  const int meshes = static_cast<int>(steps.size());
  QString head =
      history.value(QStringLiteral("converged")).toBool()
          //: %1 the tolerance with its percent sign ("2 %").
          ? QCoreApplication::translate("SimulationMesh", "Mesh convergence: settled within %1 after %n mesh(es)",
                                        nullptr, meshes)
                .arg(tolerance)
          //: %1 the tolerance with its percent sign ("2 %").
          : QCoreApplication::translate("SimulationMesh", "Mesh convergence: not settled within %1 in %n mesh(es)",
                                        nullptr, meshes)
                .arg(tolerance);
  if (history.value(QStringLiteral("rising")).toBool()) {
    head += QCoreApplication::translate(
        "SimulationMesh",
        "; the peak keeps rising, as at a sharp corner or a point load: read the results away from it");
  }
  note.prepend(head);
  note.append(convergenceDetails(history));
  return note.join(QLatin1Char('\n'));
}

QStringList convergenceDetails(const QJsonObject& history) {
  QStringList details;
  const QString loadCase = history.value(QStringLiteral("load_case")).toString();
  if (!loadCase.isEmpty()) {
    details << QCoreApplication::translate("SimulationMesh", "Every load case watched; %1 changed the most").arg(loadCase);
  }
  // A peak that keeps rising has no end to be near.
  const QJsonValue left = history.value(QStringLiteral("left"));
  if (left.isDouble() && left.toDouble() >= kLeastLeft && !history.value(QStringLiteral("rising")).toBool()) {
    //: %1 the change with its percent sign ("0.96 %").
    details << QCoreApplication::translate("SimulationMesh", "Still finer meshes would change it by about %1")
                   .arg(withUnit(QString::number(100.0 * left.toDouble(), 'g', 2), QStringLiteral("%")));
  }
  return details;
}

QString convergenceWarning(const QJsonObject& history) {
  const QString why = history.value(QStringLiteral("stopped")).toString();
  if (!why.isEmpty()) {
    return QCoreApplication::translate("SimulationMesh",
                                       "A finer mesh could not be solved. The results are of the last one that was: %1")
        .arg(modelMessage(why));
  }
  if (history.value(QStringLiteral("converged")).toBool()) {
    return QString();
  }
  const QJsonArray steps = history.value(QStringLiteral("steps")).toArray();
  const QJsonObject last = steps.at(steps.size() - 1).toObject();
  const QJsonValue change = last.value(QStringLiteral("change"));
  const QJsonValue refined = last.value(QStringLiteral("refined"));
  if (change.isDouble() && change.toDouble() <= history.value(QStringLiteral("tolerance")).toDouble() &&
      refined.isDouble() && refined.toDouble() > kStayed) {
    return QCoreApplication::translate("SimulationMesh",
                                       "The mesh did not become finer where the result is read. Give the faces there a "
                                       "local size in Mesh Settings.");
  }
  return QString();
}

QString fallbackNote(const QJsonObject& solver) {
  const QString gpu = solver.value(QStringLiteral("fallback")).toObject().value(QStringLiteral("device")).toString();
  if (gpu.isEmpty()) {
    return QString();
  }
  //: %1 the graphics card with its graphics interface ("NVIDIA GeForce RTX 3060 (Vulkan)").
  return QCoreApplication::translate("SimulationMesh",
                                     "The study did not fit in the memory of %1, so the CPU solved it.")
      .arg(gpu);
}

QString meshWarnings(const QJsonObject& results) {
  return lines(results.value(QStringLiteral("mesh")).toObject().value(QStringLiteral("warnings")));
}

QString timeStepWarnings(const QJsonObject& overTime) { return lines(overTime.value(QStringLiteral("warnings"))); }

} // namespace mitcad::simulate
