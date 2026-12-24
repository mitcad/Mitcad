// SPDX-License-Identifier: MIT
// The reactions in the Results panel (mitcad#6149; app/COMMANDS.md "The
// Simulate workspace: load cases, forces by geometry, reactions and the mesh
// before the solve"): for the load case or step shown, each support's force
// and moment, their sum and the loads' sum in the design's units; the
// pointer (or the arrow keys) on a support's line marks what it holds in the
// view.
#include "../MainWindow.hpp"
#include "../framework/Command.hpp"
#include "../framework/Json.hpp"
#include "LoadCases.hpp"
#include "SimulationUnits.hpp"

#include <functional>
#include <utility>

#include <QJsonArray>
#include <QJsonObject>

#include <TopoDS_Shape.hxx>

namespace mitcad {
namespace {

// The entry of simulation_results' `cases` of this name; an empty name: the
// only one.
QJsonObject caseOf(const CommandState& state, const QString& shown) {
  for (const QJsonValue& value : state.object(QStringLiteral("results")).value(QStringLiteral("cases")).toArray()) {
    const QJsonObject entry = value.toObject();
    if (shown.isEmpty() || str(entry, "name") == shown) {
      return entry;
    }
  }
  return QJsonObject();
}

} // namespace

InputDef MainWindow::simulationReactionsInput(std::function<QString(const CommandState&)> shownCase) {
  return noteInput(
             QStringLiteral("reactions"),
             [this, shownCase](const CommandState& state) {
               InputNote note;
               const QJsonObject shown = caseOf(state, shownCase(state));
               note.table = simulate::reactionsTable(shown, simulate::unitsFor(lengthUnit()));
               if (note.table.isEmpty()) {
                 return note;
               }
               note.text = tr("Reactions, the moments about the design's origin");
               for (const QJsonValue& value : shown.value(QStringLiteral("reactions")).toArray()) {
                 note.lineHover.append(m_simulationSupportFaces.value(str(value.toObject(), "support")));
               }
               return note;
             },
             nullptr)
      .withVisible([shownCase](const CommandState& state) {
        return caseOf(state, shownCase(state)).value(QStringLiteral("applied")).isObject();
      });
}

void MainWindow::readSimulationSupports(const QString& study) {
  m_simulationSupportFaces.clear();
  const QJsonObject definition = m_snapshot.simulationStudy(study);
  const std::pair<const char*, SelectKind> kinds[] = {
      {"faces", SelectKind::Face}, {"edges", SelectKind::Edge}, {"vertices", SelectKind::Vertex}};
  for (const QJsonValue& value : definition.value(QStringLiteral("supports")).toArray()) {
    const QJsonObject support = value.toObject();
    Selection places;
    // A support names its places without their body: they are looked for on
    // each of the study's.
    for (const QJsonValue& entry : definition.value(QStringLiteral("bodies")).toArray()) {
      const QJsonObject body = entry.toObject();
      for (const auto& [list, kind] : kinds) {
        for (const QJsonValue& name : support.value(QLatin1String(list)).toArray()) {
          const SelectionItem place{kind, str(body, "body"), name.toString(), QString(), str(body, "occurrence")};
          if (!itemShape(place).IsNull()) {
            places.append(place);
          }
        }
      }
    }
    m_simulationSupportFaces.insert(str(support, "name"), places);
  }
}

} // namespace mitcad
