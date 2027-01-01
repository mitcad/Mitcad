// SPDX-License-Identifier: MIT
// The probes a Results panel picks on the bodies: see PickedProbes.hpp.
#include "PickedProbes.hpp"

#include "../MainWindow.hpp"
#include "../framework/Json.hpp"
#include "SimulationResults.hpp"
#include "mcp/LogNames.hpp"

#include <QStringList>
#include <QtLogging>

namespace mitcad {

namespace simulate {

QJsonArray shownProbes(const CommandState& state) {
  const QJsonObject probes = state.object(QStringLiteral("probes"));
  QJsonArray out =
      state.checked(QStringLiteral("clear_probes")) ? QJsonArray() : probes.value(QStringLiteral("kept")).toArray();
  for (const QJsonValue& picked : probes.value(QStringLiteral("picked")).toArray()) {
    out.append(picked);
  }
  return out;
}

QString nextProbeName(const QJsonObject& probes) {
  QStringList taken;
  for (const char* list : {"kept", "picked"}) {
    for (const QJsonValue& probe : probes.value(QLatin1String(list)).toArray()) {
      taken << probe.toObject().value(QStringLiteral("name")).toString();
    }
  }
  int n = 1;
  while (taken.contains(QStringLiteral("P%1").arg(n))) {
    ++n;
  }
  return QStringLiteral("P%1").arg(n);
}

InputDef pathInput() {
  return selectionInput(QStringLiteral("path"), MainWindow::tr("Path"), SelectKind::Edge | SelectKind::SketchCurve, 0, 0)
      .withSketchesBehind()
      .withTooltip(MainWindow::tr("Edges or sketch curves that meet end to end; a chart shows the result along them"));
}

QJsonArray pathItems(const Selection& picks) {
  QJsonArray items;
  for (const SelectionItem& pick : picks) {
    QJsonObject item = pick.reference().toObject();
    if (!pick.occurrence.isEmpty()) {
      item.insert(QStringLiteral("occurrence"), pick.occurrence);
    }
    items.append(item);
  }
  return items;
}

Selection pathPicks(const QJsonArray& items) {
  Selection picks;
  for (const QJsonValue& value : items) {
    const QJsonObject item = value.toObject();
    SelectionItem pick;
    const bool edge = item.contains(QStringLiteral("edge"));
    pick.kind = edge ? SelectKind::Edge : SelectKind::SketchCurve;
    pick.owner = str(item, edge ? "body" : "sketch");
    pick.name = str(item, edge ? "edge" : "curve");
    pick.occurrence = str(item, "occurrence");
    picks.append(pick);
  }
  return picks;
}

InputNote curveNote(const ResultCurve& curve, const QJsonObject& answer) {
  InputNote note;
  note.text = curve.text;
  note.chart = curve.chart;
  note.notice = str(answer, "refused");
  note.noticeLevel = NoticeLevel::Warning;
  return note;
}

} // namespace simulate

bool MainWindow::keepSimulationProbes(const CommandState& state) {
  const QString study = simulationStudy();
  const QJsonObject probes = state.object(QStringLiteral("probes"));
  const bool cleared = state.checked(QStringLiteral("clear_probes")) &&
                       !probes.value(QStringLiteral("kept")).toArray().isEmpty();
  if (cleared || !probes.value(QStringLiteral("picked")).toArray().isEmpty()) {
    const QJsonArray kept = simulate::shownProbes(state);
    const simulate::ResultsMesh shown = m_simulationShown;
    const QJsonObject shownField = m_simulationShownField;
    if (!runModelCommand(
            QJsonObject{{QStringLiteral("cmd"), QStringLiteral("edit_simulation_study")},
                        {QStringLiteral("name"), study},
                        {QStringLiteral("probes"), kept}})) {
      qInfo().noquote() << QStringLiteral("Simulation probes refused: %1").arg(logname::text(m_lastError));
      return false;
    }
    QStringList names;
    for (const QJsonValue& probe : kept) {
      names << probe.toObject().value(QStringLiteral("name")).toString();
    }
    qInfo().noquote() << QStringLiteral("Simulation probes of %1: %2")
                             .arg(study, names.isEmpty() ? QStringLiteral("none") : names.join(QStringLiteral(", ")));
    // The design's refresh may have cleared the view's results: shown
    // again as they were.
    if (m_simulationShown.empty()) {
      setSimulationShown(shown);
      m_simulationShownField = shownField;
    }
  }
  return true;
}

} // namespace mitcad
