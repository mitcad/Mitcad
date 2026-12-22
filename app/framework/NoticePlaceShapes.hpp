// SPDX-License-Identifier: MIT
#pragma once

// The shapes of a notice's places given by numbers (`point`, `box`,
// mitcad#1327; `segment`, mitcad#1979), in the design's coordinates, as the
// view's notice hover paints them (MainWindow::noticeHighlights). The
// numbers are in a component's coordinates: a place's own `occurrence` (an
// occurrence path, "O1/O4") places them where it names one (mitcad#5965: an
// Affected components row whose cut failed, in the component of that row's
// occurrence, placesInOccurrence), else the placement of the body the
// notice is about. OCCT's vertices, edges and boxes.

#include <functional>

#include <QJsonObject>
#include <QString>
#include <TopLoc_Location.hxx>
#include <TopoDS_Shape.hxx>

#include "Selection.hpp"

namespace mitcad {

// A place given by numbers: its kind as a pick (Point for a point and for a
// segment of two equal points, Edge for a segment, Body for a box) and its
// shape where the design places it; the kind None for any other place, a
// null shape for numbers that are no point, a reversed or flat box.
struct NoticePlaceShape {
  SelectKind kind = SelectKind::None;
  TopoDS_Shape shape;
};

// The shape of `place`: placed by `placementOf` its `occurrence` where it
// names one, else by `bodyPlacement` (the placement of the body the notice
// is about; none in the root).
NoticePlaceShape noticePlaceShape(const QJsonObject& place, const TopLoc_Location& bodyPlacement,
                                  const std::function<TopLoc_Location(const QString&)>& placementOf);

} // namespace mitcad
