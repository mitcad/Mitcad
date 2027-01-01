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
// have it (mitcad#6728), drawn over results as well. The query runs off the
// UI thread (mitcad#8221): showSimulationGlyphs says what is wanted,
// readSimulationGlyphs asks for it once the model is idle.
#include "../MainWindow.hpp"
#include "../framework/Command.hpp"
#include "../framework/DocumentSession.hpp"
#include "../framework/Json.hpp"
#include "../framework/TestSync.hpp"
#include "../mcp/LogNames.hpp"
#include "SimulationGlyphs.hpp"

#include <algorithm>
#include <memory>
#include <mutex>
#include <utility>

#include <QJsonArray>
#include <QJsonObject>
#include <QtLogging>

#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>

namespace mitcad {

namespace {

// A glyph read that gave way is asked again after what stopped it: the
// selection card's reads go first.
constexpr int kGlyphsAgainMs = 150;

} // namespace

void MainWindow::followSimulationGlyphs() {
  // After every change of the design and of the tab: the studies' solved
  // states are read again (the buttons' checks, mitcad#5947).
  m_simulationSolvedKnown.clear();
  m_simulationMeshedKnown.clear(); // and whether they have a mesh (mitcad#6149)
  m_dropMotion.reset();            // and a drop study's pictures (mitcad#7011)
  showSimulationGlyphs();
}

void MainWindow::showSimulationGlyphs() {
  // The open panel's support or load among its study's (mitcad#6728).
  const bool draft = !m_simulationItemPreview.isEmpty();
  // Over the study's mesh (Supports and Loads, mitcad#8158).
  const bool onMesh = !draft && simulationSymbolsOverMesh();
  m_simulationSymbolsDrawnOnMesh = simulationSymbolsOverMesh();
  QString study;
  if (draft) {
    study = str(m_simulationItemPreview, "study");
  } else if (onMesh) {
    study = m_simulationShown.study;
  } else if (simulateWorkspaceShown() && !m_simulationSymbolsHidden.contains(simulationStudy())) {
    study = simulationStudy(); // none once hidden with the results
  }
  const QJsonObject definition = m_snapshot.simulationStudy(study);
  if (!draft && str(definition, "kind") == QLatin1String("airflow")) {
    // An airflow study's wind and ground (mitcad#6076).
    drawSimulationGlyphs(airflowGlyphs(study, definition.value(QStringLiteral("airflow")).toObject()), onMesh);
    return;
  }
  if (study.isEmpty()) {
    drawSimulationGlyphs(simulate::GlyphSet(), false);
    return;
  }
  simulate::GlyphsWanted wanted;
  wanted.request = QJsonObject{{QStringLiteral("query"), QStringLiteral("simulation_glyphs")},
                               {QStringLiteral("study"), study}};
  wanted.over = draft || onMesh;
  if (draft) {
    const bool support = str(m_simulationItemPreview, "list") == QStringLiteral("supports");
    wanted.request.insert(support ? QStringLiteral("support") : QStringLiteral("load"),
                          m_simulationItemPreview.value(QStringLiteral("item")));
    const QString replaced = str(m_simulationItemPreview, "replaces");
    if (!replaced.isEmpty()) {
      wanted.request.insert(QStringLiteral("replaces"), replaced);
    }
    wanted.draft = str(m_simulationItemPreview, "name");
  }
  // Another study's go now; this one's stay until the answer.
  if (m_simulationGlyphsStudy != study) {
    drawSimulationGlyphs(simulate::GlyphSet(), false);
  }
  m_simulationGlyphsStudy = study;
  ++m_simulationGlyphsAsked;
  m_simulationGlyphsWanted = std::move(wanted);
  askSimulationGlyphs();
}

void MainWindow::askSimulationGlyphs() {
  if (!m_simulationGlyphsWanted || m_simulationGlyphsQueued) {
    return;
  }
  if (m_simulationGlyphsReading != 0) {
    // One read at a time: an older one is asked to stop, and its end asks
    // for what is wanted now.
    if (m_simulationGlyphsReading != m_simulationGlyphsAsked && m_simulationGlyphsJob != nullptr &&
        m_documentSession->activeJob() == m_simulationGlyphsJob) {
      m_documentSession->cancelJob();
    }
    return;
  }
  m_simulationGlyphsQueued = true;
  m_documentSession->whenIdle(this, [this] {
    m_simulationGlyphsQueued = false;
    readSimulationGlyphs();
  });
}

void MainWindow::readSimulationGlyphs() {
  if (!m_simulationGlyphsWanted || m_simulationGlyphsReading != 0) {
    return;
  }
  if (m_documentSession->busy()) {
    askSimulationGlyphs(); // once that job is done
    return;
  }
  const quint64 asked = m_simulationGlyphsAsked;
  // The answer as the worker reads it, drawn here when the job ends.
  struct Answer {
    std::mutex lock;
    bool read = false;
    simulate::GlyphSet glyphs;
    QString error;
  };
  const auto answer = std::make_shared<Answer>();
  const auto read = [answer](int, const QJsonValue& value, const QString& error) {
    simulate::GlyphSet glyphs = error.isEmpty() ? simulate::GlyphSet::of(value.toObject()) : simulate::GlyphSet();
    const std::lock_guard<std::mutex> guard(answer->lock);
    answer->read = true;
    answer->glyphs = std::move(glyphs);
    answer->error = error;
  };
  const auto done = [this, asked, answer](const DocumentSession::AsyncResult& outcome) {
    m_simulationGlyphsReading = 0;
    m_simulationGlyphsJob = nullptr;
    if (!m_simulationGlyphsWanted) {
      return; // drawn otherwise meanwhile, or none are shown any more
    }
    if (asked != m_simulationGlyphsAsked) {
      askSimulationGlyphs(); // an older one's answer is dropped
      return;
    }
    const std::lock_guard<std::mutex> guard(answer->lock);
    if (outcome.modelChanged || (outcome.cancelled && !answer->read)) {
      TestSync::singleShot(kGlyphsAgainMs, this, [this] { askSimulationGlyphs(); });
      return;
    }
    const QString error = answer->read ? answer->error : outcome.error;
    if (!error.isEmpty()) {
      qWarning().noquote() << QStringLiteral("Simulation glyphs not read: %1").arg(logname::text(error));
    }
    const simulate::GlyphsWanted wanted = *m_simulationGlyphsWanted;
    if (!wanted.draft.isEmpty()) {
      logSimulationGlyphPreview(answer->glyphs, wanted.draft);
    }
    const QString study = m_simulationGlyphsStudy;
    drawSimulationGlyphs(answer->glyphs, wanted.over);
    m_simulationGlyphsStudy = study; // also of a study without any
  };
  // It gives way to any use of the model, a click in the view too, as the
  // selection card's reads do (mitcad#4944); a triangulation that runs then
  // goes on, and the next read takes it.
  const bool keepClicks = m_mode == Mode::Idle && !m_session;
  if (keepClicks) {
    m_viewer->setKeepsBusyClicks(true, true);
  }
  m_simulationGlyphsReading = asked;
  m_cardReadsStarting = true;
  const bool started = m_documentSession->queriesAsync(QStringLiteral("simulation glyphs"),
                                                       {m_simulationGlyphsWanted->request}, read, this, done);
  m_cardReadsStarting = false;
  if (started) {
    m_simulationGlyphsJob = m_documentSession->activeJob();
    m_cardReadsJob = m_simulationGlyphsJob;
  }
  if (m_cardReadsJob == nullptr && keepClicks) {
    m_viewer->setKeepsBusyClicks(false); // no job holds the view
  }
  if (!started) {
    m_simulationGlyphsReading = 0;
    askSimulationGlyphs();
  }
}

void MainWindow::drawSimulationGlyphs(const simulate::GlyphSet& glyphs, bool over) {
  m_simulationGlyphsWanted.reset(); // an answer on its way is older than these
  m_simulationGlyphsStudy = glyphs.study;
  m_viewer->setSimulationGlyphs(glyphs, over);
}

void MainWindow::logSimulationGlyphPreview(const simulate::GlyphSet& glyphs, const QString& name) const {
  for (const simulate::StudyGlyph& glyph : glyphs.glyphs) {
    if (glyph.name != name ||
        (glyph.kind != simulate::StudyGlyph::Kind::Support && glyph.kind != simulate::StudyGlyph::Kind::Load)) {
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
    return;
  }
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
