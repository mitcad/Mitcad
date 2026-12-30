// SPDX-License-Identifier: MIT
// The Object snap menu in the Drawing workspace (mitcad#7755,
// app/command-notes/object-snap-menu.md, DraftSnapMenu.hpp): opened on the
// sheet and on the Model tab's drawing area while a drafting command asks
// for a point. A snap checked or unchecked in it holds for the open drawing
// until it is closed (m_draftSnapChanges, sent with each drafting_snap
// query): nothing is saved and there is no undo step. The one-time actions
// are typed at the prompt.
//
// Logs (for the UI tests): "Object snap menu opened: Endpoint on, Midpoint
// off, …", "Object snap menu: Midpoint on", "Object snap menu: typed m2p"
// and "Object snap menu closed".
#include "DrawingWorkspace.hpp"

#include <QAction>
#include <QApplication>
#include <QCursor>
#include <QDebug>
#include <QGuiApplication>
#include <QJsonArray>
#include <QJsonValue>
#include <QKeySequence>
#include <QLineEdit>
#include <QMenu>

#include "../framework/Dialogs.hpp"
#include "DraftCommandLine.hpp"
#include "DraftSnap.hpp"
#include "DraftSnapMenu.hpp"
#include "DraftingCanvas.hpp"
#include "DrawingSheetView.hpp"

namespace mitcad::drawings {

void DrawingWorkspace::setUpDraftSnapMenu() {
  // After the event: on Windows the click's context menu event comes after
  // its release, and the menu runs a loop of its own.
  const auto open = [this](const QPoint& global) { afterEvent([this, global] { openDraftSnapMenu(global); }); };
  new DraftSnapMenuGesture(
      m_sheetView, DraftSnapMenuGesture::Takes::MouseAndKey,
      [this] {
        // Not while a sheet's own tool or the title block editor has the
        // clicks: the snaps leave them alone too.
        return !m_modelShown && draftAsksPoint() && m_sheetView->pick() == SheetPick::None && !m_blockEditor;
      },
      open);
  if (m_draftCanvas != nullptr) {
    new DraftSnapMenuGesture(
        m_draftCanvas, DraftSnapMenuGesture::Takes::MouseAndKey, [this] { return m_modelShown && draftAsksPoint(); },
        open);
  }
  // The command line keeps the keys while the points are clicked: its menu
  // key opens the menu while nothing is typed.
  new DraftSnapMenuGesture(
      m_draftLine->field(), DraftSnapMenuGesture::Takes::KeyOnly,
      [this] { return draftAsksPoint() && m_draftLine->field()->text().isEmpty(); }, open);
}

void DrawingWorkspace::openDraftSnapMenu(const QPoint& global) {
  if (!draftAsksPoint()) {
    return;
  }
  const QString drawing = m_drawing;
  // The drawing's own settings as they are now.
  QJsonObject snaps = draftingQuery(QJsonObject{{QStringLiteral("query"), QStringLiteral("drawing")},
                                                {QStringLiteral("drawing"), drawing},
                                                {QStringLiteral("geometry"), false}})
                          .value(QStringLiteral("drafting_snaps"))
                          .toObject();
  if (snaps.isEmpty()) {
    snaps = m_answer.value(QStringLiteral("drafting_snaps")).toObject();
  }
  QMenu menu(this);
  menu.setObjectName(QStringLiteral("draftSnapMenu"));
  menu.setAccessibleName(tr("Object snap"));
  menu.setToolTipsVisible(true);
  fillDraftSnapMenu(menu, snaps.value(QStringLiteral("running")).toArray(), m_draftSnapChanges, draftTakesTypedSnap());
  qDebug().noquote() << QStringLiteral("Object snap menu opened: %1").arg(draftSnapMenuLog(menu));
  const QAction* chosen = execMenu(&menu, global);
  // Closed with its design: the workspace may be gone.
  if (menuReleased(&menu)) {
    return;
  }
  qDebug().noquote() << QStringLiteral("Object snap menu closed");
  // Another drawing shown meanwhile has nothing of this one's.
  if (!isOpen() || m_drawing != drawing) {
    return;
  }
  if (chosen != nullptr) {
    const QString key = chosen->data().toString();
    if (chosen->isCheckable()) {
      const bool on = chosen->isChecked();
      m_draftSnapChanges.insert(key, on);
      qDebug().noquote() << QStringLiteral("Object snap menu: %1 %2")
                                .arg(key, on ? QStringLiteral("on") : QStringLiteral("off"));
      if (on && !snaps.value(QStringLiteral("object_snaps")).toBool(true)) {
        setStatus(tr("The object snaps are off. Press %1 to use the checked ones.")
                      .arg(QKeySequence(Qt::Key_F3).toString(QKeySequence::NativeText)),
                  false);
      }
    } else if (draftTakesTypedSnap()) {
      qDebug().noquote() << QStringLiteral("Object snap menu: typed %1").arg(key);
      m_draftLine->giveText(key);
    }
  }
  draftSnapAtPointer();
}

bool DrawingWorkspace::draftTakesTypedSnap() const {
  // The model's commands take a snap typed at a point, not at a distance or
  // an angle; the app's own on the line (Plot to Sheet, Linked Leader, …)
  // take none.
  return draftAsksPoint() && m_draftLine->ask() == QLatin1String("point") && !m_plot.active &&
         m_link.tool == LinkTool::None;
}

void DrawingWorkspace::draftSnapAtPointer() {
  DraftSnapper* snapper = m_modelShown ? m_canvasSnapper : m_draftSnapper;
  const QPoint global = QCursor::pos();
  const QWidget* area = drawingArea();
  // The menu took the pointer from the area (its leaving cleared the snap);
  // no move tells that it is back.
  if (QApplication::widgetAt(global) != area) {
    snapper->refresh();
    return;
  }
  const QPointF at(area->mapFromGlobal(global));
  if (m_modelShown) {
    snapper->move(m_draftCanvas->toSpace(at), 1.0 / m_draftCanvas->pixelsPerUnit());
    return;
  }
  // Shift was held for the click; the point is free only while it still is.
  m_draftFree = DrawingSheetView::dragsFreely(QGuiApplication::keyboardModifiers());
  snapper->move(m_sheetView->toSheet(at), 1.0 / m_sheetView->pixelsPerMillimetre());
}

} // namespace mitcad::drawings
