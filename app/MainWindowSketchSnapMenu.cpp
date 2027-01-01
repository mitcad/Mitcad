// SPDX-License-Identifier: MIT
// The Object snap menu in the Design workspace (mitcad#8194,
// app/command-notes/sketch-object-snap-menu.md): the drafting menu
// (drawings/DraftSnapMenu.hpp) at a point prompt of the open 2D or 3D sketch.
// The view keeps Shift + the right press, so that a navigation that pans with
// it still does; the menu opens for a still click, as every context menu of
// the view (showContextMenu). A snap checked or unchecked holds until the edit
// of the sketch ends: no command of the model, no undo step, nothing saved.
//
// Logs (for the UI tests), as the Drawing workspace's: "Object snap menu
// opened: Endpoint on, Midpoint off, …", "Object snap menu: midpoint on",
// "Object snap menu: once m2p" and "Object snap menu closed".
#include "MainWindow.hpp"

#include <QAction>
#include <QDebug>
#include <QJsonArray>
#include <QJsonObject>
#include <QMenu>

#include "OcctViewer.hpp"
#include "drawings/DraftSnapMenu.hpp"
#include "framework/Dialogs.hpp"
#include "sketch/Sketch3dController.hpp"
#include "sketch/SketchController.hpp"
#include "sketch/SketchTool.hpp"

namespace mitcad {

std::optional<sketch::SnapPrompt> MainWindow::sketchSnapPrompt() const {
  if (m_mode != Mode::Sketch || modelBusy()) {
    return std::nullopt;
  }
  return m_sketch3d != nullptr && m_sketch3d->isActive() ? m_sketch3d->snapPrompt() : m_sketch->snapPrompt();
}

void MainWindow::setUpSketchSnapMenu() {
  // The keyboard's menu key, in the view and in a value field of the sketch
  // that has the keyboard with nothing typed. After the event: the menu runs
  // a loop of its own.
  new drawings::DraftSnapMenuGesture(
      m_viewer, drawings::DraftSnapMenuGesture::Takes::KeyOnly, [this] { return sketchSnapPrompt().has_value(); },
      [this](const QPoint& global) {
        QMetaObject::invokeMethod(this, [this, global] { openSketchSnapMenu(global); }, Qt::QueuedConnection);
      });
  connect(
      m_sketch, &sketch::SketchController::snapMenuAsked, this,
      [this](const QPoint& global) { openSketchSnapMenu(global); }, Qt::QueuedConnection);
}

bool MainWindow::openSketchSnapMenu(const QPoint& global) {
  const std::optional<sketch::SnapPrompt> prompt = sketchSnapPrompt();
  if (!prompt) {
    return false;
  }
  QMenu menu(this);
  menu.setObjectName(QStringLiteral("sketchSnapMenu"));
  menu.setAccessibleName(tr("Object snap"));
  menu.setToolTipsVisible(true);
  drawings::fillDraftSnapMenu(menu, QJsonArray::fromStringList(prompt->running), QJsonObject(),
                              prompt->onceWhy.isEmpty());
  const QList<QAction*> actions = menu.actions();
  for (QAction* action : actions) {
    const QString why =
        action->isCheckable() ? prompt->without.value(action->data().toString()) : prompt->onceWhy;
    if (action->isSeparator() || why.isEmpty()) {
      continue;
    }
    // Shown, so that the menu is the same everywhere, and why not here.
    action->setChecked(false);
    action->setEnabled(false);
    action->setToolTip(why);
  }
  qDebug().noquote() << QStringLiteral("Object snap menu opened: %1").arg(drawings::draftSnapMenuLog(menu));
  const auto running = [this] {
    return m_sketch3d != nullptr && m_sketch3d->isActive()
               ? QStringLiteral("%1 %2").arg(m_sketch3d->uid()).arg(static_cast<int>(m_sketch3d->tool()))
               : QStringLiteral("%1 %2").arg(m_sketch->uid(), m_sketch->tool() ? m_sketch->tool()->name() : QString());
  };
  const QString asked = running();
  const QAction* chosen = execMenu(&menu, global);
  if (menuReleased(&menu)) {
    return true; // closed with its design
  }
  qDebug().noquote() << QStringLiteral("Object snap menu closed");
  // Another sketch or tool meanwhile (an agent's command) has its own prompt.
  if (!sketchSnapPrompt() || running() != asked) {
    return true;
  }
  const bool spatial = m_sketch3d != nullptr && m_sketch3d->isActive();
  if (chosen != nullptr) {
    const QString key = chosen->data().toString();
    if (chosen->isCheckable()) {
      const bool on = chosen->isChecked();
      qDebug().noquote() << QStringLiteral("Object snap menu: %1 %2")
                                .arg(key, on ? QStringLiteral("on") : QStringLiteral("off"));
      spatial ? m_sketch3d->setObjectSnap(key, on) : m_sketch->setObjectSnap(key, on);
    } else {
      qDebug().noquote() << QStringLiteral("Object snap menu: once %1").arg(key);
      spatial ? m_sketch3d->startSnapOnce(sketch::snapOnceOf(key)) : m_sketch->startSnapOnce(sketch::snapOnceOf(key));
    }
  }
  spatial ? m_sketch3d->resnap() : m_sketch->resnap();
  return true;
}

} // namespace mitcad
