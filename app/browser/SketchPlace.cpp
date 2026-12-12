// SPDX-License-Identifier: MIT
#include "SketchPlace.hpp"

#include <algorithm>

namespace mitcad::sketch_place {

namespace {

const QString kRoot = QStringLiteral("C0");

// The first occurrence of `component` under `level` (depth first, as
// DocumentSnapshot::firstOccurrence walks) whose eyes from the root are on
// and which the isolation keeps.
QString firstDrawn(const QVector<DocumentSnapshot::Occurrence>& level, const Selection& isolation,
                   const QString& component) {
  for (const DocumentSnapshot::Occurrence& occurrence : level) {
    if (!occurrence.visible) {
      continue;
    }
    if (occurrence.component == component && inIsolation(isolation, occurrence.path)) {
      return occurrence.path;
    }
    const QString inside = firstDrawn(occurrence.children, isolation, component);
    if (!inside.isEmpty()) {
      return inside;
    }
  }
  return QString();
}

} // namespace

bool inIsolation(const Selection& isolation, const QString& occurrence) {
  if (isolation.isEmpty() || occurrence.isEmpty()) {
    return true;
  }
  return std::any_of(isolation.begin(), isolation.end(), [&occurrence](const SelectionItem& item) {
    if (item.kind == SelectKind::Body) {
      return item.occurrence == occurrence;
    }
    return item.kind == SelectKind::Component && !item.occurrence.isEmpty() &&
           (occurrence == item.occurrence || occurrence.startsWith(item.occurrence + QLatin1Char('/')));
  });
}

bool drawnHere(const DocumentSnapshot& snapshot, const Selection& isolation, const QString& occurrence) {
  return occurrence.isEmpty() || (snapshot.isOccurrenceShown(occurrence) && inIsolation(isolation, occurrence));
}

QString drawnAt(const DocumentSnapshot& snapshot, const Selection& isolation, const QString& component,
                const QStringList& made) {
  if (component.isEmpty() || component == kRoot) {
    return QString();
  }
  for (const QString& path : made) {
    if (!path.isEmpty() && snapshot.occurrenceComponent(path) == component &&
        drawnHere(snapshot, isolation, path)) {
      return path;
    }
  }
  const QString drawn = firstDrawn(snapshot.occurrences, isolation, component);
  return drawn.isEmpty() ? snapshot.firstOccurrence(component) : drawn;
}

} // namespace mitcad::sketch_place
