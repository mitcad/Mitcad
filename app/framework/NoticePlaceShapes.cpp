// SPDX-License-Identifier: MIT
#include "NoticePlaceShapes.hpp"

#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <gp_Pnt.hxx>

#include <QJsonArray>
#include <QJsonValue>

namespace mitcad {

namespace {

// A point of a place's three numbers; false when they are not.
bool pointOf(const QJsonValue& value, gp_Pnt& point) {
  const QJsonArray xyz = value.toArray();
  if (xyz.size() != 3) {
    return false;
  }
  point.SetCoord(xyz.at(0).toDouble(), xyz.at(1).toDouble(), xyz.at(2).toDouble());
  return true;
}

} // namespace

NoticePlaceShape noticePlaceShape(const QJsonObject& place, const TopLoc_Location& bodyPlacement,
                                  const std::function<TopLoc_Location(const QString&)>& placementOf) {
  NoticePlaceShape made;
  const QString kind = place.value(QStringLiteral("kind")).toString();
  if (kind != QStringLiteral("point") && kind != QStringLiteral("segment") && kind != QStringLiteral("box")) {
    return made;
  }
  // In the component of its own occurrence where it names one (mitcad#5965).
  const QString occurrence = place.value(QStringLiteral("occurrence")).toString();
  const TopLoc_Location placed = !occurrence.isEmpty() && placementOf ? placementOf(occurrence) : bodyPlacement;
  if (kind == QStringLiteral("point")) {
    made.kind = SelectKind::Point;
    gp_Pnt at;
    if (pointOf(place.value(QStringLiteral("at")), at)) {
      made.shape = BRepBuilderAPI_MakeVertex(at).Vertex().Moved(placed);
    }
    return made;
  }
  if (kind == QStringLiteral("segment")) {
    // A straight line between two points (mitcad#1979: a Measure row's
    // distance between its points), a point where they meet.
    made.kind = SelectKind::Edge;
    gp_Pnt from;
    gp_Pnt to;
    if (pointOf(place.value(QStringLiteral("from")), from) && pointOf(place.value(QStringLiteral("to")), to)) {
      if (from.Distance(to) > 1e-9) {
        made.shape = BRepBuilderAPI_MakeEdge(from, to).Edge().Moved(placed);
      } else {
        made.kind = SelectKind::Point;
        made.shape = BRepBuilderAPI_MakeVertex(from).Vertex().Moved(placed);
      }
    }
    return made;
  }
  made.kind = SelectKind::Body;
  gp_Pnt low;
  gp_Pnt high;
  if (pointOf(place.value(QStringLiteral("min")), low) && pointOf(place.value(QStringLiteral("max")), high) &&
      high.X() > low.X() && high.Y() > low.Y() && high.Z() > low.Z()) {
    made.shape = BRepPrimAPI_MakeBox(low, high).Shape().Moved(placed);
  }
  return made;
}

} // namespace mitcad
