// SPDX-License-Identifier: MIT
// The Simulate workspace's glyphs and probes (mitcad#1335 section 14,
// mitcad#3881; app/COMMANDS.md "The Simulate workspace: glyphs, probes and
// sections"): while the Simulate workspace is shown (mitcad#5712, on any
// of its study types' tabs and while sketching in it), the current study's
// supports, loads and contacts are drawn on its bodies (the
// simulation_glyphs query, view/SimulationGlyphsOverlay.cpp), read again
// after every change of the design, of the tab and of the current study;
// Results' probes are picked on the bodies, each click's point taken into
// the design's coordinates through the occurrence it was picked in. While a
// support's or a load's panel is open its own is among them as its inputs
// have it (mitcad#6728), drawn over results as well.
#include "../MainWindow.hpp"
#include "../framework/Command.hpp"
#include "../framework/Json.hpp"
#include "../mcp/LogNames.hpp"
#include "SimulationGlyphs.hpp"

#include <algorithm>
#include <exception>
#include <utility>

#include <QJsonArray>
#include <QJsonObject>
#include <QtLogging>

#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>

namespace mitcad {

void MainWindow::followSimulationGlyphs() {
  // After every change of the design and of the tab: the studies' solved
  // states are read again (the buttons' checks, mitcad#5947).
  m_simulationSolvedKnown.clear();
  m_simulationMeshedKnown.clear(); // and whether they have a mesh (mitcad#6149)
  m_dropMotion.reset();            // and a drop study's pictures (mitcad#7011)
  showSimulationGlyphs();
}

void MainWindow::showSimulationGlyphs() {
  simulate::GlyphSet glyphs;
  // The open panel's support or load among its study's (mitcad#6728).
  const bool draft = !m_simulationItemPreview.isEmpty();
  const QString study = draft                    ? str(m_simulationItemPreview, "study")
                        : simulateWorkspaceShown() ? simulationStudy()
                                                   : QString();
  const QJsonObject definition = m_snapshot.simulationStudy(study);
  if (!draft && str(definition, "kind") == QLatin1String("airflow")) {
    // An airflow study's wind and ground (mitcad#6076).
    glyphs = airflowGlyphs(study, definition.value(QStringLiteral("airflow")).toObject());
  } else if (!study.isEmpty()) {
    QJsonObject request{{QStringLiteral("query"), QStringLiteral("simulation_glyphs")}, {QStringLiteral("study"), study}};
    if (draft) {
      const bool support = str(m_simulationItemPreview, "list") == QStringLiteral("supports");
      request.insert(support ? QStringLiteral("support") : QStringLiteral("load"),
                     m_simulationItemPreview.value(QStringLiteral("item")));
      const QString replaced = str(m_simulationItemPreview, "replaces");
      if (!replaced.isEmpty()) {
        request.insert(QStringLiteral("replaces"), replaced);
      }
    }
    try {
      glyphs = simulate::GlyphSet::of(queryObject(request));
    } catch (const std::exception& e) {
      qWarning().noquote() << QStringLiteral("Simulation glyphs not read: %1").arg(logname::text(errorText(e)));
    }
  }
  if (draft) {
    // For the UI tests: what the panel's own one has now.
    const QString name = str(m_simulationItemPreview, "name");
    for (const simulate::StudyGlyph& glyph : glyphs.glyphs) {
      if (glyph.name != name || (glyph.kind != simulate::StudyGlyph::Kind::Support &&
                                 glyph.kind != simulate::StudyGlyph::Kind::Load)) {
        continue;
      }
      float longest = 0.0f;
      for (const simulate::StudyGlyph::Arrow& arrow : glyph.arrows) {
        longest = std::max(longest, arrow.length);
      }
      qDebug().noquote() << QStringLiteral("Simulation glyph preview: %1 %2, %3 symbols, %4 arrows of %5 mm")
                                .arg(name, glyph.type)
                                .arg(glyph.anchors.size())
                                .arg(glyph.arrows.size())
                                .arg(QString::number(static_cast<double>(longest), 'f', 1));
      break;
    }
  }
  m_viewer->setSimulationGlyphs(glyphs, draft);
}

InputDef MainWindow::simulationNameInput(const QString& stem) {
  return textInput(QStringLiteral("name"), tr("Name"))
      .withTooltip(tr("Empty: its type and a number"))
      .withPlaceholderFromModel(
          [this, stem](const CommandState& state, const CommandContext&) { return simulationDefaultName(state, stem); });
}

QString MainWindow::simulationDefaultName(const CommandState& state, const QString& stem) const {
  const QJsonObject edited = state.object(QStringLiteral("edited"));
  return edited.isEmpty() ? simulationItemName(simulationStudy(), stem) : str(edited, "name");
}

QJsonObject MainWindow::simulationItemDraft(const CommandState& state, bool support, const QString& stem,
                                            QJsonObject item) const {
  const QJsonObject edited = state.object(QStringLiteral("edited"));
  const QString study = edited.isEmpty() ? simulationStudy() : str(edited, "study");
  QString name = state.text(QStringLiteral("name")).trimmed();
  if (name.isEmpty()) {
    name = simulationDefaultName(state, stem);
  }
  item.insert(QStringLiteral("name"), name);
  const QString list = support ? QStringLiteral("supports") : QStringLiteral("loads");
  // A new one of a name there is takes that one's place, as OK does it.
  const QString replaced = edited.isEmpty() ? name : str(edited, "name");
  QJsonObject draft{{QStringLiteral("study"), study},
                    {QStringLiteral("list"), list},
                    {QStringLiteral("name"), name},
                    {QStringLiteral("item"), item}};
  for (const QJsonValue& value : m_snapshot.simulationStudy(study).value(list).toArray()) {
    if (str(value.toObject(), "name") == replaced) {
      draft.insert(QStringLiteral("replaces"), replaced);
      break;
    }
  }
  return draft;
}

QString MainWindow::previewSimulationItem(const QJsonObject& draft) {
  if (draft.isEmpty() && m_simulationItemPreview.isEmpty()) {
    return QString();
  }
  m_simulationItemPreview = draft;
  if (draft.isEmpty()) {
    qDebug().noquote() << QStringLiteral("Simulation glyph preview: none");
  }
  showSimulationGlyphs();
  return QString();
}

bool MainWindow::acceptSimulationItem(const CommandState& state, const QJsonObject& draft) {
  const QJsonObject edited = state.object(QStringLiteral("edited"));
  const QString study = str(draft, "study");
  const QString name = str(draft, "name");
  const QString list = str(draft, "list");
  const QJsonObject item = draft.value(QStringLiteral("item")).toObject();
  const bool support = list == QStringLiteral("supports");
  // The study's own from here on: the change draws them.
  const QJsonObject shown = std::exchange(m_simulationItemPreview, QJsonObject());
  if (!putSimulationItem(study, list, edited.isEmpty() ? name : str(edited, "name"), item,
                         support || !edited.isEmpty() ? QString() : state.choice(QStringLiteral("load_case")))) {
    qInfo().noquote() << QStringLiteral("Simulation %1 refused: %2").arg(support ? QStringLiteral("support")
                                                                                : QStringLiteral("load"),
                                                                        logname::text(m_lastError));
    previewSimulationItem(shown);
    return false;
  }
  setSimulationStudy(study);
  qInfo().noquote() << QStringLiteral("Simulation %1 %2 in %3: %4 %5")
                           .arg(support ? QStringLiteral("support") : QStringLiteral("load"),
                                edited.isEmpty() ? QStringLiteral("added") : QStringLiteral("edited"), study, name,
                                str(item, "type"));
  return true;
}

QJsonArray MainWindow::simulationProbeAt(const SelectionItem& item) const {
  if (!item.at) {
    return QJsonArray();
  }
  gp_Pnt point((*item.at)[0], (*item.at)[1], (*item.at)[2]);
  // A body of a component: from the component's coordinates into the
  // design's, as the study places it.
  const auto placement = m_placements.constFind(item.occurrence);
  if (!item.occurrence.isEmpty() && placement != m_placements.constEnd()) {
    point.Transform(placement.value());
  }
  return QJsonArray{point.X(), point.Y(), point.Z()};
}

} // namespace mitcad
