// SPDX-License-Identifier: MIT
// What is drawn on a drawing's sheet picked and snapped to (mitcad#5553);
// see SheetDrawnPicks.hpp.
#include "SheetDrawnPicks.hpp"

#include <cmath>
#include <optional>

#include <QCoreApplication>
#include <QJsonValue>

namespace mitcad::drawings {

namespace {

// An answer's point (`at`), none when it has none.
std::optional<QPointF> answerPoint(const QJsonObject& answer) {
  const QJsonArray at = answer.value(QStringLiteral("at")).toArray();
  if (!answer.value(QStringLiteral("pick")).isObject() || at.size() != 2) {
    return std::nullopt;
  }
  return QPointF(at.at(0).toDouble(), at.at(1).toDouble());
}

} // namespace

bool takesDrawnPicks(const QString& toolId, const QString& dimensionType) {
  if (toolId == QStringLiteral("drawing.centerline") || toolId == QStringLiteral("drawing.center_mark")) {
    return true;
  }
  // A note's and a balloon's arrow (mitcad#5682).
  if (toolId == QStringLiteral("drawing.note") || toolId == QStringLiteral("drawing.balloon")) {
    return true;
  }
  if (toolId != QStringLiteral("drawing.dimension")) {
    return false;
  }
  // Tangent Near and Tangent Far (mitcad#5674) take a view's round's
  // tangent point, which the model finds on a view only.
  return dimensionType != QStringLiteral("parallel_to_edge") && dimensionType != QStringLiteral("perpendicular_to_edge") &&
         dimensionType != QStringLiteral("tangent_near") && dimensionType != QStringLiteral("tangent_far");
}

bool placeSnapsToDrawn(const QString& toolId, bool placing) {
  if (toolId == QStringLiteral("drawing.text") || toolId == QStringLiteral("drawing.custom_table") ||
      toolId == QStringLiteral("drawing.inspection_table") || toolId == QStringLiteral("drawing.notebook_page") ||
      toolId == QStringLiteral("drawing.parameter_table")) {
    return true;
  }
  return placing && (toolId == QStringLiteral("drawing.hole_table") || toolId == QStringLiteral("drawing.parts_list") ||
                     toolId == QStringLiteral("drawing.bend_table"));
}

std::optional<QPointF> drawnSnapPoint(const QJsonObject& answer) {
  if (!isDrawnAnswer(answer)) {
    return std::nullopt;
  }
  return answerPoint(answer);
}

bool isDrawnAnswer(const QJsonObject& answer) {
  const QJsonValue view = answer.value(QStringLiteral("view"));
  return view.isDouble() && view.toInt() == 0 &&
         answer.value(QStringLiteral("pick")).toObject().contains(QStringLiteral("item"));
}

bool allDrawnPicks(const QJsonArray& picks) {
  if (picks.isEmpty()) {
    return false;
  }
  for (const QJsonValue& pick : picks) {
    const QJsonObject object = pick.toObject();
    if (!object.contains(QStringLiteral("item")) || object.contains(QStringLiteral("body"))) {
      return false;
    }
  }
  return true;
}

QString drawnPickWords(const QJsonObject& answer) {
  const QString kind = answer.value(QStringLiteral("drawn")).toString();
  const QString item = answer.value(QStringLiteral("drawn_item")).toString();
  const bool arc = item == QStringLiteral("arc");
  const bool circle = item == QStringLiteral("circle");
  if (kind == QStringLiteral("intersection")) {
    return QCoreApplication::translate("DrawingWorkspace", "Intersection on Sheet");
  }
  if (kind == QStringLiteral("end")) {
    return arc ? QCoreApplication::translate("DrawingWorkspace", "End of Arc on Sheet")
               : QCoreApplication::translate("DrawingWorkspace", "End of Line on Sheet");
  }
  if (kind == QStringLiteral("middle")) {
    return QCoreApplication::translate("DrawingWorkspace", "Midpoint of Line on Sheet");
  }
  if (kind == QStringLiteral("center")) {
    return arc ? QCoreApplication::translate("DrawingWorkspace", "Center of Arc on Sheet")
               : QCoreApplication::translate("DrawingWorkspace", "Center of Circle on Sheet");
  }
  if (kind == QStringLiteral("quadrant")) {
    return arc ? QCoreApplication::translate("DrawingWorkspace", "Quadrant of Arc on Sheet")
               : QCoreApplication::translate("DrawingWorkspace", "Quadrant of Circle on Sheet");
  }
  if (kind == QStringLiteral("nearest")) {
    return arc      ? QCoreApplication::translate("DrawingWorkspace", "Point on Arc on Sheet")
           : circle ? QCoreApplication::translate("DrawingWorkspace", "Point on Circle on Sheet")
                    : QCoreApplication::translate("DrawingWorkspace", "Point on Line on Sheet");
  }
  if (arc) {
    return QCoreApplication::translate("DrawingWorkspace", "Arc on Sheet");
  }
  if (circle) {
    return QCoreApplication::translate("DrawingWorkspace", "Circle on Sheet");
  }
  return QCoreApplication::translate("DrawingWorkspace", "Line on Sheet");
}

int nearerSnap(const QJsonObject& view, const QJsonObject& sheet, const QPointF& at) {
  const std::optional<QPointF> a = answerPoint(view);
  const std::optional<QPointF> b = answerPoint(sheet);
  if (!a && !b) {
    return -1;
  }
  if (!b) {
    return 0;
  }
  if (!a) {
    return 1;
  }
  const double toView = std::hypot(a->x() - at.x(), a->y() - at.y());
  const double toSheet = std::hypot(b->x() - at.x(), b->y() - at.y());
  return toSheet < toView ? 1 : 0;
}

} // namespace mitcad::drawings
