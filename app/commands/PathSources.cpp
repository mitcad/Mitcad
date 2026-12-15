// SPDX-License-Identifier: MIT
#include "PathSources.hpp"

#include <algorithm>

#include <QObject>

namespace mitcad::cmd {

bool isOneSourcePath(const Selection& items) {
  if (items.size() <= 1) {
    return true;
  }
  const SelectionItem& first = items.first();
  return std::all_of(items.begin(), items.end(), [&first](const SelectionItem& item) {
    return item.kind != SelectKind::Feature && item.kind == first.kind && item.owner == first.owner;
  });
}

QString mixedPathProblem(const Selection& items, PathPicks picks) {
  if (isOneSourcePath(items)) {
    return QString();
  }
  if (picks == PathPicks::CurveFeatures) {
    // The reported spring (a sketch arc, a Blend Curve and a Helix Curve):
    // the same next step whatever was picked first.
    return QObject::tr("Curves of different sketches, bodies or curve features are not one path: join them with "
                       "Composite Curve (the Solid tab's Create › Curves), then pick that one curve here.");
  }
  const bool edges = std::all_of(items.begin(), items.end(),
                                 [](const SelectionItem& item) { return item.kind == SelectKind::Edge; });
  return edges ? QObject::tr("Select edges of one body.") : QObject::tr("Select curves of one sketch.");
}

} // namespace mitcad::cmd
