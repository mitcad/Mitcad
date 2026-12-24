// SPDX-License-Identifier: MIT
// The pick list of sketch editing (mitcad#2957, GitHub mitcad/Mitcad#966,
// app/COMMANDS.md "Selection"): a press on a curve of the edited sketch held
// still, with no tool running, lists the sketch's curves under it beside
// the pointer in the 3D view's pick list (view/PickList), so that a curve
// lying on another (a construction line drawn along a projected edge, a
// line over a construction line) can be picked. Which curves it lists:
// sketch/SketchPickList.
#include "SketchController.hpp"

#include <cmath>
#include <optional>

#include <QDebug>
#include <QMouseEvent>
#include <QRect>
#include <QTimer>
#include <QtLogging>

#include "../OcctViewer.hpp"
#include "../view/PickList.hpp"
#include "SketchItemList.hpp"
#include "SketchOverlay.hpp"
#include "SketchPickList.hpp"

namespace mitcad::sketch {
namespace {

// A curve this near the press is under it, as the press's own hit test
// counts it (SketchController::entityAt).
constexpr double kListCurvePixels = 6.0;
// A point this near the press is under it (mitcad#3182), as the press's own
// hit test counts it (SketchController::entityAt).
constexpr double kListPointPixels = 8.0;

double pointerDistance(const QPointF& a, const QPointF& b) {
  const QPointF d = a - b;
  return std::hypot(d.x(), d.y());
}

} // namespace

QString SketchController::pickListWords(const SelectionItem& item) const {
  if (!isActive() || item.owner != m_uid) {
    return {};
  }
  // A point by its place: "Line end", "Point (projected)" (mitcad#3182).
  if (item.kind == SelectKind::SketchPoint) {
    const PointData* point = m_model.point(item.name);
    if (point == nullptr || !point->axis.isEmpty()) {
      return {};
    }
    return pointWords(m_model, *point, projectedPoint(m_model, *point));
  }
  if (item.kind != SelectKind::SketchCurve) {
    return {};
  }
  const CurveData* curve = m_model.curve(item.name);
  if (curve == nullptr || !curve->axis.isEmpty()) {
    return {};
  }
  return curveWords(*curve, projectedCurve(m_model, *curve));
}

void SketchController::armPickList(const QPointF& position) {
  disarmPickList();
  if (m_tool || m_paused || m_editor) {
    return; // a drawing tool, a command's panel or a value editor takes the press
  }
  if (m_pickListTimer == nullptr) {
    m_pickListTimer = new QTimer(this);
    m_pickListTimer->setSingleShot(true);
    m_pickListTimer->setInterval(kPickListHoldMs);
    connect(m_pickListTimer, &QTimer::timeout, this, &SketchController::openPickList);
  }
  m_pickListPosition = position;
  m_pickListArmed = true;
  m_pickListTimer->start();
}

void SketchController::disarmPickList() {
  m_pickListArmed = false;
  if (m_pickListTimer != nullptr) {
    m_pickListTimer->stop();
  }
}

bool SketchController::pickListEvent(QEvent* event) {
  switch (event->type()) {
  case QEvent::MouseMove: {
    const auto* e = static_cast<const QMouseEvent*>(event);
    if (m_pickListHeld) {
      if ((e->buttons() & Qt::LeftButton) != 0) {
        return true; // the press that opened the list: no drag, no hover
      }
      m_pickListHeld = false; // a release the view did not get
    }
    // A press that moves is a drag, not a hold.
    if (m_pickListArmed && ((e->buttons() & Qt::LeftButton) == 0 ||
                            pointerDistance(e->position(), m_pickListPosition) > kClickPixels)) {
      disarmPickList();
    }
    return false;
  }
  case QEvent::MouseButtonPress:
  case QEvent::MouseButtonDblClick:
    // Another press (another button too): a new press arms it again.
    disarmPickList();
    return false;
  case QEvent::MouseButtonRelease: {
    disarmPickList();
    const auto* e = static_cast<const QMouseEvent*>(event);
    if (m_pickListHeld && e->button() == Qt::LeftButton) {
      // The release of the press that opened the list is the list's: no
      // click (the list stays open for a row's click).
      m_pickListHeld = false;
      return true;
    }
    return false;
  }
  default:
    return false;
  }
}

void SketchController::openPickList() {
  if (!m_pickListArmed) {
    return;
  }
  m_pickListArmed = false;
  // Still the press on a curve or a point with no tool running, not a drag
  // of it nor of a handle's tip.
  const bool onPoint = m_model.point(m_dragEntity) != nullptr;
  if (!isActive() || m_tool || m_paused || m_editor || !m_pressed || m_dragging || m_dragEntity.isEmpty() ||
      !m_dragHandlePoint.isEmpty() || (m_model.curve(m_dragEntity) == nullptr && !onPoint)) {
    return;
  }
  if (m_host.modelBusy()) {
    return; // a job owns the design: the press stays a click or a drag
  }
  const std::optional<V2> at = sketchAtF(m_pickListPosition);
  if (!at) {
    return;
  }
  // The points and curves a click could take under the selection filter
  // (mitcad#217), as the press checks its own; the points first, as a
  // click takes a point before a curve.
  const auto clickable = [this](const QString& id) {
    SelectionItem item;
    return selectionItemOf(id, item) && m_host.sketchClickable(item, false);
  };
  const QStringList points =
      pointsUnder(m_model, *at, pixel(), kListPointPixels, [&clickable](const PointData& point) {
        return clickable(point.id);
      });
  const QStringList curves =
      curvesUnder(m_model, *at, pixel(), kListCurvePixels, [&clickable](const CurveData& curve) {
        return clickable(curve.id);
      });
  if (!pickListOffered(points, curves, onPoint)) {
    return; // one point or curve: nothing to choose, the press stays a click or a drag
  }
  const QStringList listed = points + curves;
  // The press is the list's now: its moves drag nothing and its release
  // clicks nothing.
  m_pressed = false;
  m_dragEntity.clear();
  m_dragSelection.clear();
  m_dragDimension.clear();
  m_pickListHeld = true;
  m_pickListCurves = listed;
  if (m_pickList == nullptr) {
    m_pickList = new PickList(&m_viewer.viewWidget());
    connect(m_pickList, &PickList::rowHovered, this, &SketchController::hoverPickListRow);
    connect(m_pickList, &PickList::rowChosen, this, &SketchController::choosePickListRow);
    connect(m_pickList, &PickList::dismissed, this, [this](const QString& why) { closePickList(why); });
  }
  QStringList rows;
  QStringList logged;
  for (const QString& id : listed) {
    SelectionItem item;
    selectionItemOf(id, item);
    const QString words = pickListWords(item);
    rows << words;
    logged << QStringLiteral("%1 [%2]").arg(id, words);
  }
  m_pickList->open(rows, m_pickListPosition.toPoint(), m_viewer.viewWidget().rect().marginsRemoved(m_viewer.overlayInsets()),
                   m_viewer.coveredRects());
  m_overlay->update();
  const QPoint pointer = m_viewer.viewWidget().mapTo(m_viewer.viewWidget().window(), m_pickListPosition.toPoint());
  // "n curves" as before when only curves are listed, "n items" with points.
  qDebug().noquote() << QStringLiteral("Sketch pick list at %1,%2: %3 %4: %5")
                            .arg(QString::number(pointer.x()), QString::number(pointer.y()),
                                 QString::number(rows.size()),
                                 points.isEmpty() ? QStringLiteral("curves") : QStringLiteral("items"),
                                 logged.join(QStringLiteral("; ")));
  // Where a click takes each row, for UI tests.
  for (int row = 0; row < m_pickList->rowCount(); ++row) {
    const QRect place = m_pickList->rowRect(row);
    if (place.isEmpty()) {
      continue; // scrolled out of sight
    }
    const QPoint middle = m_pickList->mapTo(m_viewer.viewWidget().window(), place.center());
    qDebug().noquote() << QStringLiteral("Sketch pick list row %1 %2 at %3,%4")
                              .arg(QString::number(row + 1), logged.at(row), QString::number(middle.x()),
                                   QString::number(middle.y()));
  }
}

void SketchController::closePickList(const QString& why) {
  disarmPickList();
  m_pickListHeld = false;
  if (m_pickListCurves.isEmpty()) {
    return;
  }
  if (m_pickList != nullptr) {
    m_pickList->dismiss();
  }
  // Only the highlight a row set is taken back.
  if (m_pickListCurves.contains(m_hover)) {
    setHover(QString());
  }
  m_pickListCurves.clear();
  m_overlay->update();
  qDebug().noquote() << QStringLiteral("Sketch pick list closed: %1").arg(why);
}

void SketchController::hoverPickListRow(int row) {
  // The row's curve highlighted as the step list's rows highlight theirs.
  if (row < 0 || row >= m_pickListCurves.size()) {
    if (m_pickListCurves.contains(m_hover)) {
      setHover(QString());
    }
    return;
  }
  const QString& id = m_pickListCurves.at(row);
  setHover(id);
  qDebug().noquote() << QStringLiteral("Sketch pick list hover %1").arg(id);
}

void SketchController::choosePickListRow(int row, Qt::KeyboardModifiers modifiers) {
  if (row < 0 || row >= m_pickListCurves.size()) {
    return;
  }
  const QString id = m_pickListCurves.at(row);
  const QPointF position = m_pickListPosition;
  SelectionItem item;
  const bool known = selectionItemOf(id, item);
  qDebug().noquote() << QStringLiteral("Sketch pick list chose %1 [%2]").arg(id, pickListWords(item));
  closePickList(QStringLiteral("chosen"));
  if (!known) {
    return; // gone meanwhile
  }
  // As a click on that curve where the press was, with the keys held as
  // the row was clicked (Ctrl or Shift adds or takes it out): the
  // selection, or the command input that takes clicks, gets it.
  noteClickPlace(id, position);
  m_viewer.clickItem(item, position, modifiers);
  m_overlay->update();
}

} // namespace mitcad::sketch
