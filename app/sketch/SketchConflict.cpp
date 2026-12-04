// SPDX-License-Identifier: MIT
#include "SketchConflict.hpp"

#include <QObject>

#include "framework/UserText.hpp"

namespace mitcad::sketch {

namespace {

// The start of the ids line (core/sketch/src/conflict.rs, TRAILER).
const QString kTrailer = QStringLiteral("\n[conflicts: ");

} // namespace

ConflictText splitConflict(const QString& error) {
  ConflictText text;
  // Only what a person reads (mitcad#1612): the text before a tail with
  // the places and the agents' detail.
  text.message = userText(error);
  const qsizetype at = error.lastIndexOf(kTrailer);
  if (at < 0 || !error.endsWith(QLatin1Char(']'))) {
    return text;
  }
  const qsizetype from = at + kTrailer.size();
  const QString listed = error.mid(from, error.size() - from - 1);
  text.message = userText(error.left(at));
  text.conflict = true;
  if (listed != QStringLiteral("none")) {
    text.items = listed.split(QStringLiteral(", "), Qt::SkipEmptyParts);
  }
  return text;
}

QString drivenNotice(BlockerKind blocker) {
  switch (blocker) {
  case BlockerKind::Constraint:
    return QObject::tr("The dimension would over-constrain the sketch: added as a driven dimension; it can't hold "
                       "with a constraint of the sketch.");
  case BlockerKind::Dimension:
    return QObject::tr("The dimension would over-constrain the sketch: added as a driven dimension; it can't hold "
                       "with another dimension of the sketch.");
  case BlockerKind::Unknown:
    break;
  }
  return QObject::tr("The dimension would over-constrain the sketch: added as a driven dimension.");
}

QString replacedNotice(BlockerKind blocker) {
  switch (blocker) {
  case BlockerKind::Constraint:
    return QObject::tr("Dimension added; it replaced a constraint that blocked it.");
  case BlockerKind::Dimension:
    return QObject::tr("Dimension added; it replaced a dimension that blocked it.");
  case BlockerKind::Unknown:
    break;
  }
  return QObject::tr("Dimension added; it replaced what blocked it.");
}

QString replacedNotice(const QString& added, BlockerKind blocker) {
  switch (blocker) {
  case BlockerKind::Constraint:
    return QObject::tr("%1 added; it replaced a constraint that blocked it.").arg(added);
  case BlockerKind::Dimension:
    return QObject::tr("%1 added; it replaced a dimension that blocked it.").arg(added);
  case BlockerKind::Unknown:
    break;
  }
  return QObject::tr("%1 added; it replaced what blocked it.").arg(added);
}

QString replaceable(const ConflictText& text) {
  return text.conflict && text.items.size() == 1 ? text.items.first() : QString();
}

bool offersReplace(const ConflictText& text, RefusedBy by, bool severalSets) {
  return !replaceable(text).isEmpty() && by != RefusedBy::Inferred && !severalSets;
}

bool shiftReplaces(const ConflictText& text, RefusedBy by, bool severalSets, bool shift) {
  return shift && (by == RefusedBy::ToolPick || by == RefusedBy::DimensionValue) &&
         offersReplace(text, by, severalSets);
}

} // namespace mitcad::sketch
