// SPDX-License-Identifier: MIT
// Folding in the main window (mitcad#6759, app/command-notes/folding.md): a
// sheet part shown between its flat pattern and its finished shape. The
// panel under the 3D view (FoldingDock) says how far; each place is a
// `sheet_folding` query, whose triangles the view draws in place of the
// body (view/SheetStageOverlay.cpp). An inspection: nothing is changed or
// saved in the design. A command, a sketch or a motion study closes it, as
// they work on the finished part.
#include "../MainWindow.hpp"

#include <exception>
#include <memory>
#include <utility>
#include <vector>

#include <QJsonArray>
#include <QJsonObject>
#include <QStringList>
#include <QtLogging>

#include "../framework/CommandRegistry.hpp"
#include "../framework/CommandSession.hpp"
#include "../framework/ModelMessages.hpp"
#include "../framework/ModelWorker.hpp"
#include "../framework/UserText.hpp"
#include "../mcp/LogNames.hpp"
#include "FoldingDock.hpp"
#include "FoldingStage.hpp"

namespace mitcad {

struct SheetFolding {
  QString body;
  std::shared_ptr<sheet::StageMesh> mesh = std::make_shared<sheet::StageMesh>();
  sheet::FoldingState state;
  QJsonArray folds; // with their numbers and angles, to tell a changed sheet
  sheet::FoldingCollision collision;
  std::vector<SheetStagePlace> places; // of the occurrences shown
  bool waits = false;                  // for a job, to draw the place shown by then
};

namespace {

QString said(const std::exception& e) { return modelMessage(userText(QString::fromUtf8(e.what()))); }

QJsonArray foldsOf(const QJsonObject& answer) {
  // Without the angles they have at this stage.
  QJsonArray out;
  for (const QJsonValue& value : answer.value(QStringLiteral("folds")).toArray()) {
    QJsonObject fold = value.toObject();
    fold.remove(QStringLiteral("turned"));
    out.append(fold);
  }
  return out;
}

QJsonObject stageRequest(const QString& body, double percent, bool together) {
  return {{QStringLiteral("query"), QStringLiteral("sheet_folding")},
          {QStringLiteral("body"), body},
          {QStringLiteral("percent"), percent},
          {QStringLiteral("together"), together}};
}

} // namespace

void MainWindow::registerFoldingCommand() {
  CommandDef def;
  def.id = QStringLiteral("sheet.folding");
  def.name = tr("Folding");
  def.icon = QStringLiteral("sheet-folding");
  def.kind = CommandDef::Kind::Action;
  def.mode = CommandDef::Mode::Model;
  def.tooltip = tr("Shows the selected sheet between its flat pattern and its finished shape");
  def.keywords = {QStringLiteral("fold sequence"), QStringLiteral("bending"), QStringLiteral("press brake"),
                  QStringLiteral("animate"), QStringLiteral("collision"), QStringLiteral("carton")};
  def.enabled = [this] { return !sheetBody(false).isEmpty() || !sheetBody(true).isEmpty(); };
  def.disabledReason = [this] {
    try {
      if (queryArray(QStringLiteral("sheet_bodies")).isEmpty()) {
        return tr("the design has no sheet-metal body");
      }
    } catch (const std::exception&) {
    }
    return tr("select a sheet-metal body first");
  };
  def.run = [this] { openFolding(); };
  m_registry->add(def);
}

void MainWindow::openFolding() {
  if (m_mode != Mode::Idle || m_session) {
    showStatus(tr("Close the command to open Folding."), NoticeLevel::Error);
    return;
  }
  QJsonObject chosen = sheetBody(false);
  if (chosen.isEmpty()) {
    chosen = sheetBody(true);
  }
  const QString body = chosen.value(QStringLiteral("body")).toString();
  if (body.isEmpty()) {
    showHint(tr("Folding: select a sheet-metal body first."));
    return;
  }
  const QString name = bodyName(body);
  if (m_folding != nullptr && m_folding->body == body && m_foldingDock != nullptr) {
    m_foldingDock->show();
    m_foldingDock->raise();
    m_foldingDock->setFocus(Qt::OtherFocusReason);
    return;
  }
  bool visible = false;
  for (const BodyDisplay& shown : modelBodies()) {
    visible = visible || QString::fromStdString(shown.uid) == body;
  }
  if (!visible) {
    showHint(tr("Folding: %1 is hidden. Show it first.").arg(name));
    return;
  }
  // Its frames show the bodies where the design has them.
  stopAnimation(QStringLiteral("Folding opened"));
  auto folding = std::make_shared<SheetFolding>();
  folding->body = body;
  QJsonObject request = stageRequest(body, 100.0, m_foldingDock != nullptr && m_foldingDock->together());
  request.insert(QStringLiteral("mesh"), QStringLiteral("packed"));
  try {
    const QJsonObject answer = queryObject(request);
    if (!sheet::readStageMesh(answer, *folding->mesh)) {
      showStatus(tr("Folding: the sheet could not be drawn."), NoticeLevel::Error);
      return;
    }
    folding->state = sheet::FoldingState::fromJson(answer);
    folding->folds = foldsOf(answer);
  } catch (const std::exception& e) {
    const QString why = said(e);
    qInfo().noquote() << QStringLiteral("Folding refused: %1").arg(logname::text(why));
    showStatus(tr("Folding: %1").arg(why), NoticeLevel::Error);
    return;
  }
  if (m_foldingDock == nullptr) {
    m_foldingDock = new FoldingDock(this);
    addDockWidget(Qt::BottomDockWidgetArea, m_foldingDock);
    connect(m_foldingDock.data(), &FoldingDock::placeChanged, this, [this] { foldingMoved(); });
    connect(m_foldingDock.data(), &FoldingDock::togetherChanged, this, [this] {
      if (m_folding != nullptr) {
        // Another way: what was found on the one before is not of it.
        m_folding->collision = sheet::FoldingCollision();
        m_foldingDock->setCollision(m_folding->collision, false);
        foldingMoved();
      }
    });
    connect(m_foldingDock.data(), &FoldingDock::collisionAsked, this, [this] { findFoldingCollision(); });
    connect(m_foldingDock.data(), &FoldingDock::closed, this, [this] { endFolding(); });
  }
  m_folding = std::move(folding);
  m_foldingDock->setSheet(name);
  m_foldingDock->setState(m_folding->state);
  m_foldingDock->show();
  m_foldingDock->raise();
  m_foldingDock->setFocus(Qt::OtherFocusReason);
  qInfo().noquote() << QStringLiteral("Folding opened: %1, %2 fold(s) in %3 step(s)")
                           .arg(name)
                           .arg(m_folding->state.folds)
                           .arg(m_folding->state.steps);
  showBodies(); // the body out of the view, its stage in
}

void MainWindow::foldingMoved() {
  if (m_folding == nullptr) {
    return;
  }
  if (!modelHeld()) {
    drawFolding(false);
    return;
  }
  // While a job holds the design (mitcad#6114): the place shown by then,
  // once.
  if (!m_folding->waits) {
    m_folding->waits = true;
    whenIdle(m_foldingDock.data(), [this] {
      if (m_folding != nullptr) {
        m_folding->waits = false;
        drawFolding(false);
      }
    });
  }
}

bool MainWindow::drawFolding(bool whole) {
  if (m_folding == nullptr || m_foldingDock == nullptr) {
    return false;
  }
  SheetFolding& folding = *m_folding;
  const double percent = m_foldingDock->percent();
  QJsonObject request = stageRequest(folding.body, percent, m_foldingDock->together());
  request.insert(QStringLiteral("mesh"), whole ? QStringLiteral("packed") : QStringLiteral("moved"));
  try {
    const QJsonObject answer = queryObject(request);
    const QJsonArray folds = foldsOf(answer);
    if (!whole && folds != folding.folds) {
      return drawFolding(true); // another sheet than the one drawn
    }
    if (!sheet::readStageMesh(answer, *folding.mesh)) {
      if (!whole) {
        return drawFolding(true);
      }
      closeFolding(QStringLiteral("not drawn"));
      return false;
    }
    if (folds != folding.folds) {
      folding.folds = folds;
      folding.collision = sheet::FoldingCollision();
      m_foldingDock->setCollision(folding.collision, false);
    }
    folding.state = sheet::FoldingState::fromJson(answer);
  } catch (const std::exception& e) {
    const QString why = said(e);
    closeFolding(why);
    showStatus(tr("Folding closed: %1").arg(why), NoticeLevel::Information);
    return false;
  }
  // The fold under way, and from the stage they meet at the two walls that
  // do.
  using Look = sheet::StageMesh::Look;
  std::vector<Look>& looks = folding.mesh->looks;
  looks.assign(looks.size(), Look::Plain);
  const auto paint = [&looks](const std::vector<int>& walls, Look look) {
    for (const int wall : walls) {
      if (wall >= 0 && static_cast<std::size_t>(wall) < looks.size()) {
        looks[static_cast<std::size_t>(wall)] = look;
      }
    }
  };
  if (folding.state.turning && percent > 0.0 && percent < 100.0) {
    paint(folding.state.fold.walls, Look::Turning);
  }
  if (folding.collision.found && percent >= folding.collision.percent - 1e-6) {
    paint(folding.collision.walls, Look::Met);
  }
  m_foldingDock->setState(folding.state);
  m_viewer->setSheetStage(folding.mesh, folding.places);
  qDebug().noquote() << QStringLiteral("Folding at %1 %: %2").arg(percent, 0, 'f', 1).arg(folding.state.words());
  return true;
}

void MainWindow::findFoldingCollision() {
  if (m_folding == nullptr || m_foldingDock == nullptr || !modelReadableNow()) {
    return;
  }
  const std::shared_ptr<SheetFolding> asked = m_folding;
  const bool together = m_foldingDock->together();
  QJsonObject request = stageRequest(asked->body, 100.0, together);
  request.insert(QStringLiteral("collision"), true);
  QJsonObject answer;
  try {
    answer = jobQuery(request, tr("Looking for collisions"));
  } catch (const ComputationCancelled&) {
    qDebug().noquote() << QStringLiteral("Folding collision: canceled");
    return;
  } catch (const std::exception& e) {
    showStatus(tr("Folding: %1").arg(said(e)), NoticeLevel::Error);
    return;
  }
  // Closed, or another way chosen, while it looked.
  if (m_folding != asked || m_foldingDock->together() != together) {
    return;
  }
  asked->collision = sheet::FoldingCollision::fromJson(answer);
  const sheet::FoldingCollision& found = asked->collision;
  m_foldingDock->setCollision(found, true);
  qInfo().noquote() << QStringLiteral("Folding collision: %1").arg(found.words());
  if (found.found && found.percent != m_foldingDock->percent()) {
    m_foldingDock->setPercent(found.percent); // draws it
  } else {
    drawFolding(false);
  }
}

void MainWindow::foldBodies(std::vector<BodyDisplay>& bodies) {
  if (m_folding == nullptr) {
    return;
  }
  std::vector<BodyDisplay> rest;
  rest.reserve(bodies.size());
  m_folding->places.clear();
  for (BodyDisplay& body : bodies) {
    if (QString::fromStdString(body.uid) == m_folding->body && body.nestCopy.empty()) {
      m_folding->places.push_back({body.placement, body.color});
    } else {
      rest.push_back(std::move(body));
    }
  }
  bodies = std::move(rest);
  m_viewer->setSheetStage(m_folding->mesh, m_folding->places);
}

void MainWindow::followFolding() {
  if (m_folding != nullptr) {
    drawFolding(true);
  }
}

void MainWindow::closeFolding(const QString& why) {
  if (m_folding == nullptr) {
    return;
  }
  qDebug().noquote() << QStringLiteral("Folding closes: %1").arg(logname::text(why));
  if (m_foldingDock != nullptr) {
    m_foldingDock->close();
  }
  endFolding(); // a hidden panel says nothing
}

void MainWindow::endFolding() {
  if (m_folding == nullptr) {
    return;
  }
  m_folding.reset();
  m_viewer->setSheetStage(nullptr, {});
  qInfo().noquote() << QStringLiteral("Folding closed");
  // The body as it is.
  if (modelHeld()) {
    whenIdle(this, [this] { showBodies(); });
  } else {
    showBodies();
  }
}

void MainWindow::dropFolding() {
  if (m_folding != nullptr) {
    m_folding.reset();
    m_viewer->setSheetStage(nullptr, {});
    qInfo().noquote() << QStringLiteral("Folding dropped with its design");
  }
  if (m_foldingDock != nullptr) {
    m_foldingDock->hide();
    // A page that hid it does not show it again.
    const QString name = m_foldingDock->objectName();
    for (QStringList* hidden :
         {&m_startHiddenDocks, &m_renderHiddenDocks, &m_drawingHiddenDocks, &m_pageHiddenDocks, &m_coveredDocks}) {
      hidden->removeAll(name);
    }
  }
}

} // namespace mitcad
