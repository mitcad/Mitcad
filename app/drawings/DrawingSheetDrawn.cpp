// SPDX-License-Identifier: MIT
// What is drawn on a drawing's sheet as the drawing tools' picks and snaps
// (mitcad#5553, app/COMMANDS.md "Drawings: annotations of what is drawn on
// the sheet"): the Dimension tool, Centerline and Center Mark pick the
// lines, arcs and circles drawn on the sheet as they pick a view's edges
// (`drawing_pick` with `"view": 0`), the annotation then made on the sheet
// without a view; the sheet's Line, Arc, Circle and Rectangle and a drawn
// line's end dragged snap to their ends, middles, centres, quadrants and
// crossings as to a view's points, the nearer of the two.
#include "DrawingWorkspace.hpp"

#include <exception>

#include <QJsonArray>
#include <QJsonDocument>
#include <QtLogging>

#include "../browser/DocumentHost.hpp"
#include "DrawingSheetView.hpp"
#include "SheetDrawnPicks.hpp"

namespace mitcad::drawings {

bool DrawingWorkspace::picksDrawn() const {
  if (m_tool == nullptr || m_tool->pick != SheetPick::Picks) {
    return false;
  }
  return takesDrawnPicks(m_tool->id, toolOptions().value(QStringLiteral("type")));
}

bool DrawingWorkspace::snapsToDrawn() const {
  return (m_tool != nullptr && drawsOutside(m_tool->pick) && !m_sheetView->draggingCutLine()) ||
         m_sheetView->draggingSketchEnd();
}

std::optional<QJsonObject> DrawingWorkspace::askDrawn(QPointF at, bool snap) {
  if (!isOpen()) {
    return std::nullopt;
  }
  QJsonObject query{{QStringLiteral("query"), QStringLiteral("drawing_pick")},
                    {QStringLiteral("drawing"), m_drawing},
                    {QStringLiteral("sheet"), m_sheet},
                    {QStringLiteral("view"), 0},
                    {QStringLiteral("at"), QJsonArray{at.x(), at.y()}}};
  if (snap) {
    query.insert(QStringLiteral("want"), QStringLiteral("snap"));
    // A dragged line's end, or a dragged rectangle's corner, does not snap
    // to the item dragged.
    const QList<int> dragged = m_sheetView->draggedSketchItems();
    if (!dragged.isEmpty()) {
      QJsonArray except;
      for (const int id : dragged) {
        except.append(id);
      }
      query.insert(QStringLiteral("except"), except);
    }
  } else {
    addWanted(query, toolOptions());
  }
  try {
    const QJsonObject answer = m_host.model().queryObject(query);
    if (!isDrawnAnswer(answer)) {
      return std::nullopt;
    }
    return answer;
  } catch (const std::exception&) {
    // Nothing drawn there to take: the view's pick, or the click's own
    // place, as before.
    return std::nullopt;
  }
}

bool DrawingWorkspace::pickDrawn(QPointF at) {
  if (!picksDrawn() || (!m_pickSheet && !m_toolPicks.isEmpty())) {
    return false;
  }
  const std::optional<QJsonObject> answer = askDrawn(at, false);
  if (!answer) {
    if (!m_pickSheet) {
      return false; // a view's pick, as before
    }
    // The first pick is on the sheet: so are the others.
    qDebug().noquote() << QStringLiteral("Drawing pick: nothing drawn at %1,%2")
                              .arg(at.x(), 0, 'f', 1)
                              .arg(at.y(), 0, 'f', 1);
    m_host.showStatus(tr("Nothing drawn there: click a line, a circle or a corner drawn on the sheet."),
                      NoticeLevel::Hint);
    return true;
  }
  qDebug().noquote() << QStringLiteral("Drawing pick on the sheet: %1 %2")
                            .arg(answer->value(QStringLiteral("drawn")).toString(),
                                 QString::fromUtf8(QJsonDocument(answer->value(QStringLiteral("pick")).toObject())
                                                       .toJson(QJsonDocument::Compact)));
  m_pickSheet = true;
  takePick(*answer, 0, at);
  // A pick the tool turned down leaves nothing on the sheet.
  if (m_toolPicks.isEmpty()) {
    m_pickSheet = false;
  }
  return true;
}

bool DrawingWorkspace::placesOnDrawn() const {
  return m_tool != nullptr && placeSnapsToDrawn(m_tool->id, m_sheetView->isPlacing());
}

std::optional<QPointF> DrawingWorkspace::drawnPlace(QPointF at) {
  if (DrawingSheetView::dragsFreely(m_sheetView->releaseModifiers()) || m_host.modelBusy()) {
    return std::nullopt; // Shift or Alt: where it is clicked
  }
  const std::optional<QJsonObject> answer = askDrawn(at, true);
  if (!answer) {
    return std::nullopt;
  }
  const std::optional<QPointF> to = drawnSnapPoint(*answer);
  if (to) {
    qDebug().noquote() << QStringLiteral("Drawing place snapped to %1 on the sheet at %2,%3")
                              .arg(answer->value(QStringLiteral("drawn")).toString())
                              .arg(to->x(), 0, 'f', 2)
                              .arg(to->y(), 0, 'f', 2);
  }
  return to;
}

bool DrawingWorkspace::refusedMixedPick(QPointF at, const std::optional<QJsonObject>& viewAnswer) {
  // One annotation's picks are all of one view or all drawn on the sheet
  // (mitcad#5682, as the user guide says): a click on a line drawn on the
  // sheet where the view picks nothing is no pick of the view's.
  if (m_pickSheet || m_toolPicks.isEmpty() || !picksDrawn()) {
    return false;
  }
  if (viewAnswer && viewAnswer->value(QStringLiteral("pick")).isObject()) {
    return false;
  }
  if (!askDrawn(at, false)) {
    return false;
  }
  qDebug().noquote() << QStringLiteral("Drawing pick: what is drawn on the sheet after a view's pick refused at %1,%2")
                            .arg(at.x(), 0, 'f', 1)
                            .arg(at.y(), 0, 'f', 1);
  m_host.showStatus(tr("One annotation's picks are all on one view or all drawn on the sheet: click the view "
                       "again, or press Esc and start on the sheet."),
                    NoticeLevel::Hint);
  return true;
}

} // namespace mitcad::drawings
