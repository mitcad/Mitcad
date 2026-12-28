// SPDX-License-Identifier: MIT
// The drawing Dimension tool's right-click menu over a circle, an arc or a
// round face (mitcad#4285, GitHub mitcad/Mitcad#1402, app/COMMANDS.md
// "Drawing Dimension: Tangent Near and Tangent Far"): Center, Tangent Near
// and Tangent Far, as a sketch's Dimension offers them (mitcad#1540,
// mitcad#2451), and Cancel. A choice is the click's pick: the round's centre,
// or its tangent point nearest or furthest from the other pick, which the
// model finds (`drawing_pick` with `tangent`). Elsewhere the right click is
// the tool's Esc (mitcad#1404).
//
// Since mitcad#5674 (GitHub mitcad/Mitcad#1771): the Type Tangent Near and
// Tangent Far take the same tangent points by a click (tangentTypePick),
// whichever of the two picks is the round; and while both measured picks
// of Auto, Linear or Aligned are placed, the right click offers Parallel
// to Edge and Perpendicular to Edge (openDirectionMenu), whose edge is
// clicked next.
//
// Since mitcad#6962 (GitHub mitcad/Mitcad#1964) Re-attach of a dimension has
// both menus too, while it asks one of the two picks it measures between
// (reattachAsksMeasured): the choice goes on as Re-attach's click or Type
// does (takeReattachPick, chooseReattachDirection), its log lines start
// with "Drawing Re-attach tool menu".
#include "DrawingWorkspace.hpp"
#include "framework/ModelMessages.hpp"

#include <exception>
#include <functional>
#include <optional>
#include <utility>

#include <QAction>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QJsonValue>
#include <QMenu>
#include <QStringList>
#include <QtLogging>

#include "../browser/DocumentHost.hpp"
#include "../framework/Dialogs.hpp"
#include "../mcp/LogNames.hpp"
#include "DrawingSheetView.hpp"

namespace mitcad::drawings {

namespace {

// The Dimension tool's Type Parallel to Edge or Perpendicular to Edge
// (mitcad#5429): its third pick is the edge that sets the direction.
bool byEdge(const QString& type) {
  return type == QStringLiteral("parallel_to_edge") || type == QStringLiteral("perpendicular_to_edge");
}

// A `drawing_pick` answer's straight edge on the sheet (its `line` item's
// ends), for `from_edge`; empty for any other pick (a centre picked on its
// mark's line is a point).
QJsonArray answerEdge(const QJsonObject& answer) {
  if (answer.value(QStringLiteral("seen")).toString() != QStringLiteral("line") ||
      answer.value(QStringLiteral("center_line")).toBool()) {
    return {};
  }
  const QJsonArray line =
      answer.value(QStringLiteral("items")).toArray().at(0).toObject().value(QStringLiteral("line")).toArray();
  return line.size() == 2 ? line : QJsonArray();
}

QString compactJson(const QJsonValue& value) {
  return value.isObject() ? QString::fromUtf8(QJsonDocument(value.toObject()).toJson(QJsonDocument::Compact))
                          : QStringLiteral("null");
}

} // namespace

QString DrawingWorkspace::toolMenuLog() const {
  return m_reattach != 0 ? QStringLiteral("Drawing Re-attach tool menu") : QStringLiteral("Drawing tool menu");
}

std::function<bool()> DrawingWorkspace::toolMenuStands() const {
  const QPair<int, int> asked(m_reattach, m_reattachIndex);
  const DrawingToolDef* const tool = m_tool; // none for Re-attach
  const bool placing = m_sheetView->isPlacing();
  return [this, asked, tool, placing] {
    return isOpen() && m_tool == tool && QPair<int, int>(m_reattach, m_reattachIndex) == asked &&
           (tool != nullptr || asked.first != 0) && m_sheetView->isPlacing() == placing;
  };
}

void DrawingWorkspace::showToolMenu(const QList<ToolMenuEntry>& choices, const QPoint& global) {
  QMenu menu(this);
  QStringList entries;
  const auto add = [this, &menu, &entries](const QString& text, bool enabled, const std::function<void()>& act) {
    // After the menu: the choice runs with the menu closed.
    QAction* action = menu.addAction(text, this, [this, act] { afterEvent(act); });
    action->setEnabled(enabled);
    entries << (enabled ? text : QStringLiteral("%1 (disabled)").arg(text));
  };
  for (const ToolMenuEntry& choice : choices) {
    add(choice.text, choice.enabled, choice.choose);
  }
  menu.addSeparator();
  // The Esc of the tool or of Re-attach.
  add(tr("Cancel"), true, [this] { escape(); });
  qDebug().noquote() << QStringLiteral("%1: %2").arg(toolMenuLog(), entries.join(QStringLiteral(" | ")));
  execMenu(&menu, global);
}

bool DrawingWorkspace::openTangentMenu(int view, const QPointF& at, const QPoint& global) {
  if (!isOpen() || m_host.modelBusy()) {
    return false;
  }
  // The view the pick is on, and the pick made already (null: none).
  int on = 0;
  QJsonValue made;
  if (m_reattach != 0) {
    // Re-attach (mitcad#6962), where its click may pick too.
    if (!reattachAsksMeasured() || !reattachTakesView(view)) {
      return false;
    }
    on = view;
    made = view == m_reattachView ? reattachOther() : QJsonValue();
  } else {
    if (m_tool == nullptr || m_tool->id != QStringLiteral("drawing.dimension") || m_tool->pick != SheetPick::Picks ||
        m_tool->annotationType == nullptr) {
      return false;
    }
    // Auto, Linear and Aligned; a radius or a diameter has nothing to choose.
    const QString type = m_tool->annotationType(toolOptions());
    if (type != QStringLiteral("dimension") && type != QStringLiteral("linear")) {
      return false;
    }
    // While it takes a pick: before its picks are placed, or while the
    // Auto's one pick is placed and may still get a second.
    if (m_sheetView->isPlacing() && !picksWhilePlacing()) {
      return false;
    }
    // Not for the edge that sets a dimension's direction (mitcad#5674): a
    // straight edge, never a round's point.
    if (m_toolPicks.size() == 2 && byEdge(toolOptions().value(QStringLiteral("type")))) {
      return false;
    }
    // Every pick of one annotation is on the view of the first.
    on = m_pickView != 0 ? m_pickView : view;
    made = m_toolPicks.size() == 1 ? m_toolPicks.first() : QJsonValue();
  }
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
    answer = readModel().queryObject(query);
  } catch (const std::exception&) {
    return false;
  }
  const QJsonValue round = answer.value(QStringLiteral("pick"));
  if (!round.isObject()) {
    return false;
  }
  // Near and Far against the other pick: the one picked already, not this
  // round itself.
  const bool other = made.isObject() && made != round;
  const QString words = pickAnswerWords(answer);
  const std::function<bool()> stands = toolMenuStands();
  // Shown once the right click's release is done: the menu's own event
  // loop does not run inside the sheet's mouse event.
  afterEvent([this, on, at, global, other, words, stands] {
    if (!stands()) {
      return;
    }
    const auto choose = [this, on, at, stands](const QString& side) {
      return [this, side, on, at, stands] {
        if (stands()) {
          chooseTangent(side, on, at);
        }
      };
    };
    qDebug().noquote() << QStringLiteral("%1 over %2").arg(toolMenuLog(),
                                                           words.isEmpty() ? tr("Item of the view") : words);
    showToolMenu({{tr("Center"), true, choose(QStringLiteral("center"))},
                  {tr("Tangent Near"), other, choose(QStringLiteral("near"))},
                  {tr("Tangent Far"), other, choose(QStringLiteral("far"))}},
                 global);
  });
  return true;
}

void DrawingWorkspace::chooseTangent(const QString& side, int view, QPointF at) {
  // The tool or Re-attach, its picks and the sheet are as they were when
  // the menu opened (toolMenuStands).
  const bool placing = m_sheetView->isPlacing();
  if (placing && !picksWhilePlacing()) {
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
  if (m_reattach != 0) {
    reattachWanted(query);
    if (side != QStringLiteral("center")) {
      addReattachFrom(query);
    }
  } else {
    addWanted(query, toolOptions());
  }
  QJsonObject answer;
  try {
    answer = readModel().queryObject(query);
  } catch (const std::exception& e) {
    qDebug().noquote() << QStringLiteral("%1 refused: %2").arg(toolMenuLog(), logname::text(e.what()));
    setStatus(mitcad::modelMessage(e.what()), true);
    return;
  }
  const QJsonValue pick = answer.value(QStringLiteral("pick"));
  qDebug().noquote() << QStringLiteral("%1 chose %2: %3")
                            .arg(toolMenuLog(), side,
                                 pick.isObject() ? pickAnswerWords(answer) : QStringLiteral("nothing"));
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
  // As the click's pick (pickRequested, reattachPick): the hover's question
  // gives way.
  m_hoverTimer->stop();
  m_hoverView = -1;
  if (m_reattach != 0) {
    m_sheetView->setHoverMarks(QJsonArray());
    m_sheetView->setHoverWords(QString());
    takeReattachPick(answer, view);
    return;
  }
  takePick(answer, view, at);
}

bool DrawingWorkspace::tangentTypePick(int view, QPointF at) {
  if (m_tool == nullptr || m_tool->id != QStringLiteral("drawing.dimension") || m_toolPicks.size() != 1 ||
      m_pickSheet || view <= 0) {
    return false;
  }
  const QString side = dimensionTangentSide(optionValue(*m_tool, toolOptions(), QStringLiteral("type")));
  if (side.isEmpty()) {
    return false;
  }
  // A round there: its tangent point against the first pick, as the
  // right-click menu's choice takes it (`from`, `from_edge`).
  QJsonObject query{{QStringLiteral("query"), QStringLiteral("drawing_pick")},
                    {QStringLiteral("drawing"), m_drawing},
                    {QStringLiteral("sheet"), m_sheet},
                    {QStringLiteral("view"), view},
                    {QStringLiteral("at"), QJsonArray{at.x(), at.y()}},
                    {QStringLiteral("tangent"), side},
                    {QStringLiteral("outline"), true}};
  addWanted(query, toolOptions());
  QJsonObject answer;
  try {
    answer = readModel().queryObject(query);
  } catch (const std::exception& e) {
    qDebug().noquote() << QStringLiteral("Drawing pick: tangent refused: %1").arg(logname::text(e.what()));
    setStatus(mitcad::modelMessage(e.what()), true);
    return true;
  }
  if (answer.value(QStringLiteral("pick")).isObject()) {
    qDebug().noquote() << QStringLiteral("Drawing pick: tangent %1 point: %2").arg(side, pickAnswerWords(answer));
    takePick(answer, view, at);
    return true;
  }
  // No round there: the plain pick, and the round picked first takes its
  // tangent point against it. Nothing there, or the same again: the
  // plain pick's hint.
  const std::optional<QJsonObject> plain = askPick(view, at);
  if (!plain) {
    return true;
  }
  const QJsonValue second = plain->value(QStringLiteral("pick"));
  if (!second.isObject() || m_toolPicks.contains(second)) {
    takePick(*plain, view, at);
    return true;
  }
  QJsonObject first;
  try {
    first = tangentOfPicked(m_pickView, m_toolPicks.first(), side, *plain);
  } catch (const std::exception& e) {
    qDebug().noquote() << QStringLiteral("Drawing pick: tangent refused: %1").arg(logname::text(e.what()));
    setStatus(mitcad::modelMessage(e.what()), true);
    return true;
  }
  if (!first.value(QStringLiteral("pick")).isObject()) {
    qDebug().noquote() << QStringLiteral("Drawing pick: no round for the tangent at %1,%2")
                              .arg(at.x(), 0, 'f', 1)
                              .arg(at.y(), 0, 'f', 1);
    m_host.showStatus(tr("Tangent Near and Tangent Far measure to a circle, an arc or a rounded face: click one."),
                      NoticeLevel::Hint);
    return true;
  }
  replaceFirstPick(first);
  takePick(*plain, view, at);
  return true;
}

QJsonObject DrawingWorkspace::tangentOfPicked(int view, const QJsonValue& pick, const QString& side,
                                              const QJsonObject& other) {
  QJsonObject query{{QStringLiteral("query"), QStringLiteral("drawing_pick")},
                    {QStringLiteral("drawing"), m_drawing},
                    {QStringLiteral("sheet"), m_sheet},
                    {QStringLiteral("view"), view},
                    {QStringLiteral("pick"), pick},
                    {QStringLiteral("tangent"), side},
                    {QStringLiteral("outline"), true}};
  // Against the other pick: a straight edge along its normal, else its
  // point along the line from it.
  const QJsonArray from = other.value(QStringLiteral("at")).toArray();
  if (from.size() == 2) {
    query.insert(QStringLiteral("from"), from);
  }
  const QJsonArray edge = answerEdge(other);
  if (!edge.isEmpty()) {
    query.insert(QStringLiteral("from_edge"), edge);
  }
  return readModel().queryObject(query);
}

void DrawingWorkspace::replaceFirstPick(const QJsonObject& answer) {
  if (m_toolPicks.isEmpty()) {
    return;
  }
  m_toolPicks.replace(0, answer.value(QStringLiteral("pick")));
  // Its marks before the others'.
  QJsonArray items = answer.value(QStringLiteral("items")).toArray();
  const qsizetype own = items.size();
  for (qsizetype i = m_firstPickItems; i < m_pickItems.size(); ++i) {
    items.append(m_pickItems.at(i));
  }
  m_pickItems = items;
  m_firstPickItems = own;
  const QJsonArray point = answer.value(QStringLiteral("at")).toArray();
  if (point.size() == 2 && !m_pickPoints.isEmpty()) {
    m_pickPoints[0] = QPointF(point.at(0).toDouble(), point.at(1).toDouble());
  }
  // A round's point, no straight edge.
  m_firstPickEdge.reset();
  m_sheetView->setPickMarks(m_pickItems);
  qDebug().noquote() << QStringLiteral("Drawing picked tangent point of the first pick: %1: %2")
                            .arg(pickAnswerWords(answer), compactJson(answer.value(QStringLiteral("pick"))));
}

bool DrawingWorkspace::openDirectionMenu(int view, const QPointF& /*at*/, const QPoint& global) {
  if (!isOpen() || m_host.modelBusy()) {
    return false;
  }
  QString type;
  if (m_reattach != 0) {
    // Re-attach places nothing (mitcad#6962): while it asks a pick it
    // measures from or to, on the view its picks are on.
    if (!reattachAsksMeasured() || view != m_reattachView) {
      return false;
    }
    type = m_reattachChoice;
  } else {
    if (m_tool == nullptr || m_tool->id != QStringLiteral("drawing.dimension") || m_tool->pick != SheetPick::Picks) {
      return false;
    }
    // Both measured picks placed, on a view (the edge is the view's), no
    // direction chosen yet.
    if (!m_sheetView->isPlacing() || m_toolPicks.size() != 2 || !m_placingAlong.isEmpty() || m_pickSheet ||
        m_pickView <= 0) {
      return false;
    }
    type = optionValue(*m_tool, m_options.value(m_tool->id), QStringLiteral("type"));
  }
  // Auto, Linear and Aligned: a distance between two picks.
  if (type != QStringLiteral("auto") && type != QStringLiteral("linear") && type != QStringLiteral("aligned")) {
    return false;
  }
  const std::function<bool()> stands = toolMenuStands();
  // Shown once the right click's release is done, as the tangent menu.
  afterEvent([this, global, stands] {
    if (!stands()) {
      return;
    }
    const auto choose = [this, stands](const QString& along) {
      return [this, along, stands] {
        if (stands()) {
          chooseDirection(along);
        }
      };
    };
    qDebug().noquote() << (m_reattach != 0
                               ? QStringLiteral("%1 while pick %2 is asked").arg(toolMenuLog()).arg(m_reattachIndex + 1)
                               : QStringLiteral("%1 while placing %2 picks").arg(toolMenuLog()).arg(m_toolPicks.size()));
    showToolMenu({{tr("Parallel to Edge"), true, choose(QStringLiteral("parallel_to_edge"))},
                  {tr("Perpendicular to Edge"), true, choose(QStringLiteral("perpendicular_to_edge"))}},
                 global);
  });
  return true;
}

void DrawingWorkspace::chooseDirection(const QString& along) {
  if (m_reattach != 0) {
    qDebug().noquote() << QStringLiteral("%1 chose %2").arg(toolMenuLog(), along);
    chooseReattachDirection(along);
    return;
  }
  // The tool and its two picks as they were when the menu opened.
  if (m_tool == nullptr || m_tool->id != QStringLiteral("drawing.dimension") || !isOpen() ||
      !m_sheetView->isPlacing() || m_toolPicks.size() != 2) {
    return;
  }
  m_placingAlong = along;
  qDebug().noquote() << QStringLiteral("Drawing tool menu chose %1: the edge that sets the direction next").arg(along);
  // The placing ends; the two picks stay, marked; the next click takes the
  // edge (pickRequested, takePick), then the placing goes on.
  m_sheetView->cancelPicks();
  m_sheetView->setPickMarks(m_pickItems);
  showHint();
}

} // namespace mitcad::drawings
