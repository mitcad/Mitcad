// SPDX-License-Identifier: MIT
#include "CutContext.hpp"

#include <QJsonArray>
#include <QJsonValue>
#include <QStringList>

namespace mitcad::cmd {
namespace {

// The path of the occurrence of the `components` query's tree that places
// `component` first (depth first); empty when it is placed nowhere. With
// `shownOnly`, the first one shown with every occurrence above it.
QString firstPlacing(const QJsonArray& level, const QString& parent, const QString& component, bool shownOnly) {
  for (const QJsonValue& value : level) {
    const QJsonObject occurrence = value.toObject();
    if (shownOnly && !occurrence.value(QStringLiteral("visible")).toBool(true)) {
      continue;
    }
    const QString uid = occurrence.value(QStringLiteral("uid")).toString();
    const QString path = parent.isEmpty() ? uid : parent + QLatin1Char('/') + uid;
    if (occurrence.value(QStringLiteral("component")).toString() == component) {
      return path;
    }
    const QString inside =
        firstPlacing(occurrence.value(QStringLiteral("children")).toArray(), path, component, shownOnly);
    if (!inside.isEmpty()) {
      return inside;
    }
  }
  return QString();
}

// `seen` walked down the `components` query's tree (mitcad#5413): the
// longest start of it whose last occurrence places `component` (the
// root's empty path for the root), whether there is one, and whether the
// tree lists every occurrence of `seen`.
struct PathWalk {
  bool listed = true;
  bool placing = false;
  QString placed;
};

PathWalk walkPath(const QJsonObject& components, const QString& component, const QString& seen) {
  PathWalk walk;
  walk.placing = component.isEmpty() || component == QStringLiteral("C0");
  QJsonArray level = components.value(QStringLiteral("occurrences")).toArray();
  QString path;
  const QStringList uids = seen.split(QLatin1Char('/'), Qt::SkipEmptyParts);
  for (const QString& uid : uids) {
    QJsonObject found;
    for (const QJsonValue& value : level) {
      if (value.toObject().value(QStringLiteral("uid")).toString() == uid) {
        found = value.toObject();
        break;
      }
    }
    if (found.isEmpty()) {
      walk.listed = false;
      break;
    }
    path = path.isEmpty() ? uid : path + QLatin1Char('/') + uid;
    if (found.value(QStringLiteral("component")).toString() == component) {
      walk.placing = true;
      walk.placed = path;
    }
    level = found.value(QStringLiteral("children")).toArray();
  }
  return walk;
}

} // namespace

QString firstOccurrencePath(const QJsonObject& components, const QString& component) {
  if (component.isEmpty() || component == QStringLiteral("C0")) {
    return QString();
  }
  return firstPlacing(components.value(QStringLiteral("occurrences")).toArray(), QString(), component, false);
}

QString seenOccurrencePath(const QJsonObject& components, const QString& component) {
  if (component.isEmpty() || component == QStringLiteral("C0")) {
    return QString();
  }
  const QString shown =
      firstPlacing(components.value(QStringLiteral("occurrences")).toArray(), QString(), component, true);
  return shown.isEmpty() ? firstOccurrencePath(components, component) : shown;
}

QString contextPathToWrite(const QJsonObject& components, const QString& component) {
  const QString seen = seenOccurrencePath(components, component);
  return seen == firstOccurrencePath(components, component) ? QString() : seen;
}

QString cutContextPath(const QJsonObject& components, const QString& component, const QString& seen,
                       const QString& home) {
  const PathWalk walk = walkPath(components, component, seen);
  if (walk.placing) {
    return walk.placed;
  }
  const PathWalk kept = walkPath(components, component, home);
  return kept.placing && kept.placed == home ? home : seenOccurrencePath(components, component);
}

bool repairCutContext(QJsonObject& scope, const QJsonObject& components) {
  const QJsonObject context = scope.value(QStringLiteral("context")).toObject();
  if (context.isEmpty()) {
    return false;
  }
  const QString component = context.value(QStringLiteral("component")).toString(QStringLiteral("C0"));
  const QString occurrence = context.value(QStringLiteral("occurrence")).toString();
  const PathWalk walk = walkPath(components, component, occurrence);
  // Only a path known to place another component is repaired: one the
  // tree does not list (not placed at this point of the timeline) the
  // model says itself.
  if (!walk.listed || (walk.placing && walk.placed == occurrence)) {
    return false;
  }
  // The first occurrence whatever is shown: the links saved with such a
  // scope lead there (mitcad#6471).
  const QString path = walk.placing ? walk.placed : firstOccurrencePath(components, component);
  if (path == occurrence) {
    // A component placed nowhere: nothing better to name.
    return false;
  }
  QJsonObject repaired = context;
  repaired.insert(QStringLiteral("occurrence"), path);
  scope.insert(QStringLiteral("context"), repaired);
  // An explicit scope's own component named at that occurrence too
  // (ownTargetAtContext copied the context there, mitcad#4588).
  QJsonObject targets = scope.value(QStringLiteral("targets")).toObject();
  QJsonArray included = targets.value(QStringLiteral("included")).toArray();
  bool moved = false;
  for (qsizetype i = 0; i < included.size(); ++i) {
    QJsonObject target = included.at(i).toObject();
    if (target.value(QStringLiteral("component")).toString(QStringLiteral("C0")) == component &&
        target.value(QStringLiteral("occurrence")).toString() == occurrence) {
      target.insert(QStringLiteral("occurrence"), path);
      included.replace(i, target);
      moved = true;
    }
  }
  if (moved) {
    targets.insert(QStringLiteral("included"), included);
    scope.insert(QStringLiteral("targets"), targets);
  }
  return true;
}

} // namespace mitcad::cmd
