// SPDX-License-Identifier: MIT
// Manufacturing Check's list in the window (mitcad#7292;
// app/command-notes/manufacturing-check.md): under the panel's inputs
// (CommandPanel::addSection), filled by the inspection as each component is
// checked. A method chosen there sets the component's property, outside the
// panel's undo range as a light bulb does, so that Cancel keeps it. A row
// under the pointer paints its places, a finding clicked is zoomed to. Any
// change of the design while the panel is open checks what changed again.
#include "MainWindow.hpp"

#include <utility>

#include <Bnd_Box.hxx>
#include <QDebug>
#include <QJsonArray>
#include <QJsonObject>
#include <QPointer>
#include <QStringList>
#include <QtLogging>

#include "OcctViewer.hpp"
#include "commands/CheckGeometry.hpp"
#include "commands/ManufacturingCheck.hpp"
#include "commands/ManufacturingCheckView.hpp"
#include "framework/Command.hpp"
#include "framework/CommandPanel.hpp"
#include "framework/CommandSession.hpp"
#include "framework/TestSync.hpp"

namespace mitcad {
namespace {

QString checkId() { return QStringLiteral("inspect.manufacturing_check"); }
QString hoverSource() { return QStringLiteral("manufacturing check"); }

} // namespace

void MainWindow::addManufacturingCheck(CommandPanel& panel, const CommandDef& def) {
  if (def.id != checkId()) {
    return;
  }
  auto* view = new ManufacturingCheckView(&panel);
  ManufacturingCheckView::Actions actions;
  actions.methodChosen = [this](const QString& component, const QString& method) {
    chooseManufacturingMethod(component, method);
  };
  actions.hovered = [this](const QJsonArray& places) { hoverNoticePlaces(hoverSource(), places, {}); };
  actions.clicked = [this](const QJsonObject& finding) {
    // The place with something round it, as a row of Check Geometry shows
    // its own.
    const QString link = checkFindingLink(finding);
    const QStringList numbers = link.mid(4).split(QLatin1Char(','));
    if (link.isEmpty() || numbers.size() != 6) {
      return;
    }
    Bnd_Box box;
    box.Update(numbers.at(0).toDouble(), numbers.at(1).toDouble(), numbers.at(2).toDouble(), numbers.at(3).toDouble(),
               numbers.at(4).toDouble(), numbers.at(5).toDouble());
    m_viewer->frameBox(box);
    qDebug().noquote() << QStringLiteral("Manufacturing Check: shows %1").arg(link);
  };
  view->setActions(std::move(actions));
  m_manufacturingView = view;
  m_manufacturingRevision = -1;
  const QPointer<ManufacturingCheckView> guarded(view);
  panel.addSection(view, [guarded] { return guarded ? guarded->places() : QStringList(); });
}

void MainWindow::showManufacturingCheck(const QJsonObject& answer) {
  if (auto* view = static_cast<ManufacturingCheckView*>(m_manufacturingView.data())) {
    if (!modelBusy()) {
      m_manufacturingRevision = documentRevision();
    }
    view->setAnswer(answer);
  }
}

void MainWindow::chooseManufacturingMethod(const QString& component, const QString& method) {
  if (!m_session || m_session->def().id != checkId()) {
    return;
  }
  // The refresh that follows finds the design changed
  // (followManufacturingCheck).
  const bool set = m_session->runVisibility(QJsonArray{manufacturingMethodCommand(component, method)}, QString());
  if (!set) {
    // Refused (a design that cannot be changed): the list as it was.
    if (auto* view = static_cast<ManufacturingCheckView*>(m_manufacturingView.data())) {
      view->showAgain();
    }
  }
}

void MainWindow::followManufacturingCheck() {
  if (m_manufacturingView.isNull() || m_manufacturingRevision < 0 || !m_session || m_session->done() ||
      m_session->def().id != checkId() || modelBusy() || documentRevision() == m_manufacturingRevision) {
    return;
  }
  m_manufacturingRevision = -1; // once for this change
  const QPointer<CommandSession> session = m_session;
  TestSync::singleShot(0, this, [this, session] {
    if (session && session == m_session && !session->done()) {
      session->designChangedBeside(QStringLiteral("a change of the design"));
    }
  });
}

void MainWindow::endManufacturingCheck() {
  if (m_noticeHoverSource == hoverSource()) {
    hoverNoticePlaces(hoverSource(), QJsonArray(), {});
  }
  m_manufacturingRevision = -1;
}

} // namespace mitcad
