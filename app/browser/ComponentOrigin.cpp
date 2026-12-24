// SPDX-License-Identifier: MIT
#include "ComponentOrigin.hpp"

#include "SketchPlace.hpp"

#include <algorithm>
#include <cmath>
#include <functional>

#include <QJsonArray>
#include <QObject>
#include <QStringList>

namespace mitcad::component_origin {

namespace {

const QString kRootComponent = QStringLiteral("C0");

QString activeOf(const DocumentSnapshot& snapshot) {
  return snapshot.activeComponent.isEmpty() ? kRootComponent : snapshot.activeComponent;
}

const DocumentSnapshot::Occurrence* occurrenceAt(const DocumentSnapshot& snapshot, const QString& path) {
  const QVector<DocumentSnapshot::Occurrence>* level = &snapshot.occurrences;
  const DocumentSnapshot::Occurrence* reached = nullptr;
  for (const QString& uid : path.split(QLatin1Char('/'), Qt::SkipEmptyParts)) {
    reached = nullptr;
    for (const DocumentSnapshot::Occurrence& occurrence : *level) {
      if (occurrence.uid == uid) {
        reached = &occurrence;
        break;
      }
    }
    if (reached == nullptr) {
      return nullptr;
    }
    level = &reached->children;
  }
  return reached;
}

// An occurrence's place in the design (4 rows of 4 numbers) that leaves
// what it holds where it is; no rows count as none.
bool identity(const QJsonArray& rows) {
  for (int row = 0; row < std::min(3, static_cast<int>(rows.size())); ++row) {
    const QJsonArray values = rows.at(row).toArray();
    for (int column = 0; column < 4; ++column) {
      if (std::abs(values.at(column).toDouble() - (row == column ? 1.0 : 0.0)) > 1e-9) {
        return false;
      }
    }
  }
  return true;
}

} // namespace

bool isOriginDatum(const QString& uid) {
  static const QStringList origin = {QStringLiteral("xy"), QStringLiteral("xz"), QStringLiteral("yz"),
                                     QStringLiteral("x"),  QStringLiteral("y"),  QStringLiteral("z"),
                                     QStringLiteral("origin")};
  return origin.contains(uid);
}

bool isOriginItem(const SelectionItem& item) {
  return (item.kind == SelectKind::Plane || item.kind == SelectKind::Axis || item.kind == SelectKind::Point) &&
         isOriginDatum(item.owner);
}

bool componentActive(const DocumentSnapshot& snapshot) { return activeOf(snapshot) != kRootComponent; }

QString originOccurrence(const DocumentSnapshot& snapshot) {
  if (!componentActive(snapshot)) {
    return QString();
  }
  // Where a sketch of the component that keeps no place of its own is
  // drawn (mitcad#4478): its first shown occurrence that the isolation
  // keeps, so that a sketch on an origin plane is edited where it will be
  // drawn; without an isolation the first shown one (mitcad#1194), as
  // DocumentSnapshot::firstOccurrence gives it.
  return sketch_place::drawnAt(snapshot, snapshot.isolation, activeOf(snapshot), QStringList());
}

QString drawnAt(const DocumentSnapshot& snapshot) {
  const QString at = originOccurrence(snapshot);
  if (at.isEmpty()) {
    return QString();
  }
  const DocumentSnapshot::Occurrence* placed = occurrenceAt(snapshot, at);
  return placed == nullptr || identity(placed->world) ? QString() : at;
}

bool rootOriginAside(const DocumentSnapshot& snapshot) { return !drawnAt(snapshot).isEmpty(); }

bool drawnFor(const DocumentSnapshot& snapshot, const QString& component, const QString& occurrence) {
  // Not while its origins are hidden for it alone (mitcad#3997).
  return componentActive(snapshot) && activeOf(snapshot) == component && !occurrence.isEmpty() &&
         originOccurrence(snapshot) == occurrence &&
         snapshot.folderShown(component, DocumentSnapshot::Folder::Origins);
}

bool drawnByEye(const DocumentSnapshot& snapshot, const QString& component, const QString& occurrence) {
  // The active component's own is drawn as before, whatever its eye says;
  // the root's has the Origin folder's light bulb.
  if (occurrence.isEmpty() || component.isEmpty() || component == kRootComponent ||
      component == activeOf(snapshot) || !snapshot.occurrenceOrigins.contains(occurrence) ||
      snapshot.occurrenceComponent(occurrence) != component) {
    return false;
  }
  // View › Show › Origins (in the whole design and in the occurrences on
  // its path, mitcad#5530), the root's Origin folder's light bulb, the
  // component's own Hide Origins (mitcad#3997), the occurrence's light
  // bulb with those above it, and Isolate.
  return snapshot.originShown && snapshot.showOrigins && snapshot.kindShownAt(QStringLiteral("origins"), occurrence) &&
         snapshot.folderShown(component, DocumentSnapshot::Folder::Origins) &&
         sketch_place::drawnHere(snapshot, snapshot.isolation, occurrence);
}

QStringList eyeDrawnOccurrences(const DocumentSnapshot& snapshot) {
  QStringList drawn;
  if (snapshot.occurrenceOrigins.isEmpty()) {
    return drawn; // the usual case, asked on every refresh
  }
  const std::function<void(const QVector<DocumentSnapshot::Occurrence>&)> walk =
      [&](const QVector<DocumentSnapshot::Occurrence>& level) {
        for (const DocumentSnapshot::Occurrence& occurrence : level) {
          if (drawnByEye(snapshot, occurrence.component, occurrence.path)) {
            drawn << occurrence.path;
          }
          walk(occurrence.children);
        }
      };
  walk(snapshot.occurrences);
  return drawn;
}

QString originComponent(const DocumentSnapshot& snapshot, const SelectionItem& item) {
  if (!isOriginItem(item)) {
    return QString();
  }
  return item.occurrence.isEmpty() ? activeOf(snapshot) : snapshot.occurrenceComponent(item.occurrence);
}

bool ownOrigin(const DocumentSnapshot& snapshot, const SelectionItem& item) {
  return isOriginItem(item) && originComponent(snapshot, item) == activeOf(snapshot);
}

QString foreignOriginRefusal(const DocumentSnapshot& snapshot, const SelectionItem& item) {
  if (!isOriginItem(item) || ownOrigin(snapshot, item)) {
    return QString();
  }
  const QString component = originComponent(snapshot, item);
  const QString picked = occurrenceName(snapshot, item.occurrence);
  if (component.isEmpty()) {
    return QObject::tr("That origin is no longer in the design.");
  }
  return QObject::tr("The origin of %1 is that component's own: activate %1 to use it, or pick the active "
                     "component's origin.")
      .arg(picked);
}

QString occurrenceName(const DocumentSnapshot& snapshot, const QString& path) {
  const QVector<DocumentSnapshot::Occurrence>* level = &snapshot.occurrences;
  const DocumentSnapshot::Occurrence* reached = nullptr;
  for (const QString& uid : path.split(QLatin1Char('/'), Qt::SkipEmptyParts)) {
    const DocumentSnapshot::Occurrence* next = nullptr;
    for (const DocumentSnapshot::Occurrence& occurrence : *level) {
      if (occurrence.uid == uid) {
        next = &occurrence;
        break;
      }
    }
    if (next == nullptr) {
      return snapshot.componentName(kRootComponent);
    }
    reached = next;
    level = &next->children;
  }
  return reached != nullptr ? reached->name : snapshot.componentName(kRootComponent);
}

QString originRefusal(const DocumentSnapshot& snapshot, const SelectionItem& item, bool takesOtherOrigins) {
  if (!takesOtherOrigins) {
    return foreignOriginRefusal(snapshot, item);
  }
  // The root's own (no occurrence) and any component's at an occurrence
  // that is in the design.
  if (isOriginItem(item) && !item.occurrence.isEmpty() && occurrenceAt(snapshot, item.occurrence) == nullptr) {
    return QObject::tr("That origin is no longer in the design.");
  }
  return QString();
}

bool rootOriginSelectable(const DocumentSnapshot& snapshot, bool takesOtherOrigins) {
  return takesOtherOrigins || !rootOriginAside(snapshot);
}

} // namespace mitcad::component_origin
