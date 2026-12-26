// SPDX-License-Identifier: MIT
// CommandContext::itemText (mitcad#1741): a picked item named in words for
// the texts a person sees, apart from Command.cpp so that targets without
// the selection's code (test_drag_proxy) link Command.cpp alone.
#include "framework/Command.hpp"
#include "framework/Selection.hpp"
#include "library/MountFrames.hpp"
#include "view/OriginPlaneNames.hpp"

#include <exception>

#include <QCoreApplication>
#include <QJsonArray>
#include <QJsonObject>
#include <QStringList>

namespace mitcad {

namespace {

const QString kRootComponent = QStringLiteral("C0");

// The name of the component `uid` in the `components` answer; empty when
// it has none.
QString componentNameIn(const QJsonObject& components, const QString& uid) {
  for (const QJsonValue& value : components.value(QStringLiteral("components")).toArray()) {
    const QJsonObject component = value.toObject();
    if (component.value(QStringLiteral("uid")).toString() == uid) {
      return component.value(QStringLiteral("name")).toString();
    }
  }
  return QString();
}

// The occurrence a path of uids from the root leads to in the `components`
// answer; empty when it leads nowhere.
QJsonObject occurrenceIn(const QJsonObject& components, const QString& path) {
  QJsonArray level = components.value(QStringLiteral("occurrences")).toArray();
  QJsonObject reached;
  for (const QString& uid : path.split(QLatin1Char('/'), Qt::SkipEmptyParts)) {
    reached = QJsonObject();
    for (const QJsonValue& value : level) {
      if (value.toObject().value(QStringLiteral("uid")).toString() == uid) {
        reached = value.toObject();
        break;
      }
    }
    if (reached.isEmpty()) {
      return reached;
    }
    level = reached.value(QStringLiteral("children")).toArray();
  }
  return reached;
}

} // namespace

QString CommandContext::ofOtherOrigin(const SelectionItem& item, const QString& label) const {
  // Read only for an item that may be another's: one at an occurrence, or
  // the root's own while the active component's origin is drawn elsewhere.
  const QString drawnAt = item.occurrence.isEmpty() ? originDrawnAt() : QString();
  if (item.occurrence.isEmpty() && drawnAt.isEmpty()) {
    return label;
  }
  QJsonObject components;
  try {
    components = queryObject({{QStringLiteral("query"), QStringLiteral("components")}});
  } catch (const std::exception&) {
    return label; // the model could not be asked
  }
  const QString active = components.value(QStringLiteral("active")).toString(kRootComponent);
  QString owner;
  if (item.occurrence.isEmpty()) {
    owner = active == kRootComponent ? QString() : componentNameIn(components, kRootComponent);
  } else {
    const QJsonObject occurrence = occurrenceIn(components, item.occurrence);
    if (!occurrence.isEmpty() && occurrence.value(QStringLiteral("component")).toString() != active) {
      owner = occurrence.value(QStringLiteral("name")).toString();
    }
  }
  return owner.isEmpty() ? label : QCoreApplication::translate("Selection", "%1 of %2").arg(label, owner);
}

QString CommandContext::itemText(const SelectionItem& item) const {
  QString kind = SelectionItem::kindText(item.kind);
  if (!kind.isEmpty()) {
    kind[0] = kind[0].toUpper();
  }
  // "<kind> of <owner>" by the owner's name; the kind alone when the owner
  // has none (never its uid).
  const auto of = [&kind](const QString& name, const QString& uid) {
    return name.isEmpty() || name == uid ? kind
                                         : QCoreApplication::translate("Selection", "%1 of %2").arg(kind, name);
  };
  const auto named = [&kind](const QString& name, const QString& uid) {
    return name.isEmpty() || name == uid ? kind : name;
  };
  static const QStringList origin = {QStringLiteral("xy"), QStringLiteral("xz"), QStringLiteral("yz"),
                                     QStringLiteral("x"),  QStringLiteral("y"),  QStringLiteral("z")};
  try {
    // A saved input kept as saved (mitcad#4669): what it is, never its
    // saved value.
    if (isKeptInput(item)) {
      return keptInputText(item);
    }
    // A BUILD joint's origin on a part's mount frame (mitcad#1885): by its
    // end, and the part's name; never the frame's reference.
    if (isMountFrame(item)) {
      const QString part = mountFramePart(item);
      const QString partName = part.isEmpty() ? QString() : featureName(part);
      const QString frame = mountFrameName(item);
      const bool hasName = !partName.isEmpty() && partName != part;
      if (frame == QStringLiteral("end_a")) {
        return hasName ? QCoreApplication::translate("Selection", "End A frame of %1").arg(partName)
                       : QCoreApplication::translate("Selection", "End A frame");
      }
      if (frame == QStringLiteral("end_b")) {
        return hasName ? QCoreApplication::translate("Selection", "End B frame of %1").arg(partName)
                       : QCoreApplication::translate("Selection", "End B frame");
      }
      return hasName ? QCoreApplication::translate("Selection", "Mount frame of %1").arg(partName)
                     : QCoreApplication::translate("Selection", "Mount frame");
    }
    // A whole sketch text as one profile (mitcad#4339, `r{t5}`): one entry
    // named after the text, never as a region.
    if (isWholeTextProfile(item)) {
      const QString sketch = featureName(item.owner);
      return sketch.isEmpty() || sketch == item.owner
                 ? QCoreApplication::translate("Selection", "Text")
                 : QCoreApplication::translate("Selection", "Text of %1").arg(sketch);
    }
    switch (item.kind) {
    case SelectKind::Face:
    case SelectKind::Edge:
    case SelectKind::Vertex:
      return of(bodyName(item.owner), item.owner);
    case SelectKind::Body:
      return named(bodyName(item.owner), item.owner);
    case SelectKind::Profile:
    case SelectKind::SketchCurve:
    case SelectKind::SketchPoint:
    case SelectKind::SketchConstraint:
    case SelectKind::SketchDimension:
      return of(featureName(item.owner), item.owner);
    case SelectKind::Plane:
    case SelectKind::Axis:
    case SelectKind::Point:
      if (item.owner == QStringLiteral("origin")) {
        return ofOtherOrigin(item, QCoreApplication::translate("Selection", "Origin"));
      }
      if (origin.contains(item.owner)) {
        // An origin plane by the name Preferences gives it (mitcad#3284),
        // as its Browser row; the built-in "Origin XY" without one.
        return ofOtherOrigin(item, originPlaneLabel(item.owner, QCoreApplication::translate("Selection", "Origin %1")
                                                                    .arg(item.owner.toUpper())));
      }
      // A joint origin named after its mount frame: the frame in words
      // (mitcad#6920).
      return named(mountOriginWords(featureName(item.owner)), item.owner);
    case SelectKind::Sketch:
    case SelectKind::Feature:
      return named(featureName(item.owner), item.owner);
    default:
      return kind;
    }
  } catch (const std::exception&) {
    return kind; // the model could not be asked
  }
}

} // namespace mitcad
