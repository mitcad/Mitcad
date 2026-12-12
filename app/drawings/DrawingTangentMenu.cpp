// SPDX-License-Identifier: MIT
// The drawing Dimension tool's right-click menu over a circle, an arc or a
// round face (mitcad#4285, GitHub mitcad/Mitcad#1402, app/COMMANDS.md
// "Drawing Dimension: Tangent Near and Tangent Far"): Center, Tangent Near
// and Tangent Far, as a sketch's Dimension offers them (mitcad#1540,
// mitcad#2451), and Cancel. A choice is the click's pick: the round's centre,
// or its tangent point nearest or furthest from the other pick, which the
// model finds (`drawing_pick` with `tangent`). Elsewhere the right click is
// the tool's Esc (mitcad#1404).
#include "DrawingWorkspace.hpp"
#include "framework/ModelMessages.hpp"

#include <exception>
#include <functional>
#include <utility>

#include <QAction>
#include <QMenu>
#include <QStringList>
#include <QTimer>
#include <QtLogging>

#include "../browser/DocumentHost.hpp"
#include "../framework/Dialogs.hpp"
#include "DrawingSheetView.hpp"

namespace mitcad::drawings {

bool DrawingWorkspace::openTangentMenu(int view, const QPointF& at, const QPoint& global) {
  if (m_tool == nullptr || m_tool->id != QStringLiteral("drawing.dimension") ||
      m_tool->pick != SheetPick::Picks || m_tool->annotationType == nullptr || !isOpen() || m_host.modelBusy()) {
    return false;
  }
  // Auto, Linear and Aligned; a radius or a diameter has nothing to choose.
  const QString type = m_tool->annotationType(m_options.value(m_tool->id));
  if (type != QStringLiteral("dimension") && type != QStringLiteral("linear")) {
    return false;
  }
  // While it takes a pick: before its picks are placed, or while the Auto's
  // one pick is placed and may still get a second.
  const bool placing = m_sheetView->isPlacing();
  if (placing && !picksWhilePlacing()) {
    return false;
  }
  // Every pick of one annotation is on the view of the first.
  const int on = m_pickView != 0 ? m_pickView : view;
  if (on <= 0) {
    return false;
  }
  // A circle, an arc or a round face under the pointer, as a click there
  // finds it.
  const QJsonObject query{{QStringLiteral("query"), QStringLiteral("drawing_pick")},
                          {QStringLiteral("drawing"), m_drawing},
                          {QStringLiteral("sheet"), m_sheet},
                          {QStringLiteral("view"), on},
                          {QStringLiteral("at"), QJsonArray{at.x(), at.y()}},
                          {QStringLiteral("want"), QStringLiteral("circle")},
                          {QStringLiteral("outline"), true}};
  QJsonObject answer;
  try {
    answer = m_host.model().queryObject(query);
  } catch (const std::exception&) {
    return false;
  }
  const QJsonValue round = answer.value(QStringLiteral("pick"));
  if (!round.isObject()) {
    return false;
  }
  // Near and Far against the other pick: the one picked already, not this
  // round itself.
  const bool other = m_toolPicks.size() == 1 && m_toolPicks.first() != round;
  const QString words = pickAnswerWords(answer);
  // Shown once the right click's release is done: the menu's own event
  // loop does not run inside the sheet's mouse event.
  QTimer::singleShot(0, this, [this, on, at, global, other, words, placing] {
    if (m_tool == nullptr || m_sheetView->isPlacing() != placing) {
      return;
    }
    QMenu menu(this);
    QStringList entries;
    const auto add = [this, &menu, &entries](const QString& text, bool enabled, std::function<void()> act) {
      QAction* action = menu.addAction(text, this, std::move(act));
      action->setEnabled(enabled);
      entries << (enabled ? text : QStringLiteral("%1 (disabled)").arg(text));
    };
    const auto choose = [this, on, at, placing](const QString& side) {
      return [this, side, on, at, placing] {
        // After the menu: the pick asked with the menu closed.
        QTimer::singleShot(0, this, [this, side, on, at, placing] { chooseTangent(side, on, at, placing); });
      };
    };
    add(tr("Center"), true, choose(QStringLiteral("center")));
    add(tr("Tangent Near"), other, choose(QStringLiteral("near")));
    add(tr("Tangent Far"), other, choose(QStringLiteral("far")));
    menu.addSeparator();
    add(tr("Cancel"), true, [this] { QTimer::singleShot(0, this, [this] { escape(); }); });
    qDebug().noquote() << QStringLiteral("Drawing tool menu over %1")
                              .arg(words.isEmpty() ? tr("Item of the view") : words);
    qDebug().noquote() << QStringLiteral("Drawing tool menu: %1").arg(entries.join(QStringLiteral(" | ")));
    execMenu(&menu, global);
  });
  return true;
}

void DrawingWorkspace::chooseTangent(const QString& side, int view, QPointF at, bool placing) {
  // The tool, its picks and the sheet as they were when the menu opened.
  if (m_tool == nullptr || m_tool->id != QStringLiteral("drawing.dimension") || !isOpen() ||
      m_sheetView->isPlacing() != placing || (placing && !picksWhilePlacing())) {
    return;
  }
  QJsonObject query{{QStringLiteral("query"), QStringLiteral("drawing_pick")},
                    {QStringLiteral("drawing"), m_drawing},
                    {QStringLiteral("sheet"), m_sheet},
                    {QStringLiteral("view"), view},
                    {QStringLiteral("at"), QJsonArray{at.x(), at.y()}},
                    {QStringLiteral("tangent"), side},
                    {QStringLiteral("outline"), true}};
  // Its type and its first pick (`from`, `from_edge`), as a click's.
  addWanted(query, m_options.value(m_tool->id));
  QJsonObject answer;
  try {
    answer = m_host.model().queryObject(query);
  } catch (const std::exception& e) {
    qDebug().noquote() << QStringLiteral("Drawing tool menu refused: %1").arg(e.what());
    setStatus(mitcad::modelMessage(e.what()), true);
    return;
  }
  const QJsonValue pick = answer.value(QStringLiteral("pick"));
  qDebug().noquote() << QStringLiteral("Drawing tool menu chose %1: %2")
                            .arg(side, pick.isObject() ? pickAnswerWords(answer) : QStringLiteral("nothing"));
  if (!pick.isObject()) {
    return;
  }
  if (placing) {
    // The Auto's second pick while its first is placed, as a click on it
    // then (secondPick); the same pick again places nothing new.
    if (m_toolPicks.contains(pick)) {
      return;
    }
    addPick(answer, m_pickView, at);
    placePicks();
    return;
  }
  // As the click's pick (pickRequested): the hover's question gives way.
  m_hoverTimer->stop();
  m_hoverView = -1;
  takePick(answer, view, at);
}

} // namespace mitcad::drawings
