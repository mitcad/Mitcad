// SPDX-License-Identifier: MIT
#include "MountRows.hpp"

#include <functional>
#include <utility>

#include <QCoreApplication>
#include <QJsonArray>
#include <QJsonValue>
#include <QLatin1Char>
#include <QLatin1String>
#include <QtLogging>

#include "ComponentColors.hpp"
#include "DocumentSnapshot.hpp"

// The rows' texts keep the contexts they were translated in: the browser
// controller's, which made the rows first, and the strip's for a cell's.

namespace mitcad {

namespace {

QJsonObject mountWhere(const DocumentSnapshot& snapshot, const char* key, const QString& value) {
  if (!value.isEmpty()) {
    for (const QJsonValue& entry : snapshot.buildMounts) {
      const QJsonObject mount = entry.toObject();
      if (mount.value(QLatin1String(key)).toString() == value) {
        return mount;
      }
    }
  }
  return QJsonObject();
}

// A mount of a set (mitcad#4606): Mount Component's Count and Spacing, or a
// pattern of a mount, made each copy its own mount; the row tells which set
// it is in and how many it holds. Empty for a mount in none.
QString setText(const DocumentSnapshot& snapshot, const QJsonObject& mount) {
  const QString component = mount.value(QStringLiteral("component")).toString();
  const QString own = mount.value(QStringLiteral("set")).toString();
  const QString lead = own.isEmpty() ? component : own;
  QJsonObject first;
  QStringList members; // the copies, in the order the model lists them
  for (const QJsonValue& value : snapshot.buildMounts) {
    const QJsonObject other = value.toObject();
    const QString uid = other.value(QStringLiteral("component")).toString();
    if (uid == lead) {
      first = other;
    } else if (other.value(QStringLiteral("set")).toString() == lead) {
      members << uid;
    }
  }
  if (members.isEmpty() || first.isEmpty()) {
    return QString();
  }
  const int count = static_cast<int>(members.size()) + 1;
  const QJsonObject repeat = first.value(QStringLiteral("mount")).toObject().value(QStringLiteral("repeat")).toObject();
  const QJsonValue spacing = repeat.value(QStringLiteral("distance"));
  const QString apart = spacing.isDouble() ? QStringLiteral("%1 mm").arg(spacing.toDouble()) : spacing.toString();
  const QString leadName = first.value(QStringLiteral("name")).toString();
  if (own.isEmpty()) {
    return repeat.isEmpty()
               ? QCoreApplication::translate("mitcad::BrowserController",
                                             "Set: the first of %1, mounted by a pattern")
                     .arg(count)
               : QCoreApplication::translate("mitcad::BrowserController", "Set: the first of %1, %2 apart")
                     .arg(count)
                     .arg(apart);
  }
  const int index = static_cast<int>(members.indexOf(component)) + 2;
  return repeat.isEmpty() ? QCoreApplication::translate("mitcad::BrowserController",
                                                        "Set: copy %1 of %2 of %3, mounted by a pattern")
                                .arg(index)
                                .arg(count)
                                .arg(leadName)
                          : QCoreApplication::translate("mitcad::BrowserController",
                                                        "Set: copy %1 of %2 of %3, %4 apart")
                                .arg(index)
                                .arg(count)
                                .arg(leadName, apart);
}

} // namespace

QJsonObject mountOfJoint(const DocumentSnapshot& snapshot, const QString& joint) {
  return mountWhere(snapshot, "joint", joint);
}

QJsonObject mountOfComponent(const DocumentSnapshot& snapshot, const QString& component) {
  return mountWhere(snapshot, "component", component);
}

QVector<MountItem> mountItems(const DocumentSnapshot& snapshot, const QJsonObject& mount, bool inTree) {
  QVector<MountItem> rows;
  if (mount.isEmpty()) {
    return rows;
  }
  const QString component = mount.value(QStringLiteral("component")).toString();
  const QString name = mount.value(QStringLiteral("name")).toString();
  const QString joint = mount.value(QStringLiteral("joint")).toString();
  const auto base = [&](MountItem::Kind kind) {
    MountItem row;
    row.kind = kind;
    row.mount = component;
    row.mountName = name;
    row.mountJoint = joint;
    return row;
  };
  // A row's colour mark (mitcad#4578): the timeline's colour of the
  // component it belongs to, none for the root's.
  const auto colourOf = [&](const QString& owner) { return componentColorIndex(snapshot.components, owner); };
  // A feature's row: what it is in words, then its name.
  const auto featureRow = [&](const QString& uid) {
    const DocumentSnapshot::Feature* feature = snapshot.feature(uid);
    MountItem row = base(MountItem::Kind::Joint);
    if (feature == nullptr) {
      return row;
    }
    row.uid = uid;
    row.features = QStringList{uid};
    row.icon = featureIcon(feature->type);
    row.colour = colourOf(feature->markComponent());
    if (feature->type == QStringLiteral("construction_point")) {
      row.kind = MountItem::Kind::Point;
      row.text = QCoreApplication::translate("mitcad::BrowserController", "Point: %1").arg(feature->name);
    } else if (feature->type == QStringLiteral("hole")) {
      row.kind = MountItem::Kind::Hole;
      row.text = QCoreApplication::translate("mitcad::BrowserController", "Hole: %1").arg(feature->name);
    } else if (feature->type == QStringLiteral("joint")) {
      row.text = QCoreApplication::translate("mitcad::BrowserController", "Joint: %1").arg(feature->name);
    } else {
      row.kind = MountItem::Kind::Point; // another feature the mount made: edited as one
      row.text = feature->name;
    }
    return row;
  };
  if (MountItem row = featureRow(joint); !row.uid.isEmpty()) {
    rows.append(row);
  }
  QVector<MountItem> points;
  QVector<MountItem> holes;
  for (const QJsonValue& add : mount.value(QStringLiteral("adds")).toArray()) {
    const QString uid = add.toString();
    if (!uid.startsWith(QLatin1Char('F'))) {
      continue; // the hardware: its own rows below
    }
    MountItem row = featureRow(uid);
    if (row.uid.isEmpty()) {
      continue;
    }
    (row.kind == MountItem::Kind::Hole ? holes : points).append(row);
  }
  rows += points;
  rows += holes;
  {
    MountItem row = base(MountItem::Kind::Component);
    row.uid = component;
    row.text = QCoreApplication::translate("mitcad::BrowserController", "Component: %1").arg(name);
    row.icon = QStringLiteral("component");
    row.occurrence = snapshot.firstOccurrence(component);
    row.colour = colourOf(component);
    rows.append(row);
  }
  // The set it is in, for a mount shown by itself: a click edits the mount,
  // as the component's row (a repeated set as one).
  if (const QString set = inTree ? QString() : setText(snapshot, mount); !set.isEmpty()) {
    MountItem row = base(MountItem::Kind::Component);
    row.uid = component;
    row.icon = QStringLiteral("build-mount");
    row.colour = colourOf(component);
    row.text = set;
    rows.append(row);
    qDebug().noquote() << QStringLiteral("Mount list set for Mount %1: %2").arg(name, row.text);
  }
  // The cell holds what the mount did (mitcad#4578): the component's mount
  // setup frames it holds and, for a copy the mount made, the copy's own
  // features, after the component's row.
  const auto componentFeatureRow = [&](const QString& uid, MountItem::Kind kind) {
    MountItem row = featureRow(uid);
    row.kind = kind;
    if (const DocumentSnapshot::Feature* feature = snapshot.feature(uid); feature != nullptr) {
      // A frame's joint origin by its name in words (mitcad#7050), the log
      // with the name as it is.
      const auto named = [kind](const QString& text) {
        return kind == MountItem::Kind::Setup
                   ? QCoreApplication::translate("mitcad::BrowserController", "Mount setup: %1").arg(text)
                   : QCoreApplication::translate("mitcad::BrowserController", "Copied feature: %1").arg(text);
      };
      row.text = named(feature->shownName());
      row.logged = named(feature->name);
    }
    return row;
  };
  const std::pair<const char*, MountItem::Kind> folded[] = {
      {"setup", MountItem::Kind::Setup}, {"component_features", MountItem::Kind::ComponentFeature}};
  for (const auto& [key, kind] : folded) {
    for (const QJsonValue& value : mount.value(QLatin1String(key)).toArray()) {
      if (MountItem row = componentFeatureRow(value.toString(), kind); !row.uid.isEmpty()) {
        rows.append(row);
      }
    }
  }
  for (const QJsonValue& value : mount.value(QStringLiteral("hardware")).toArray()) {
    const QJsonObject part = value.toObject();
    MountItem row = base(MountItem::Kind::Hardware);
    row.uid = part.value(QStringLiteral("part")).toString();
    row.text = QCoreApplication::translate("mitcad::BrowserController", "Fastener: %1")
                   .arg(part.value(QStringLiteral("name")).toString());
    row.icon = QStringLiteral("build-fasteners");
    for (const char* key : {"part", "joint"}) {
      if (const QString uid = part.value(QLatin1String(key)).toString(); !uid.isEmpty()) {
        row.features << uid;
      }
    }
    row.occurrence = snapshot.firstOccurrence(part.value(QStringLiteral("component")).toString());
    row.colour = colourOf(part.value(QStringLiteral("component")).toString());
    if (!row.uid.isEmpty()) {
      rows.append(row);
    }
  }
  return rows;
}

MountItem mountRow(const DocumentSnapshot& snapshot, const QJsonObject& mount, const QString& name) {
  MountItem row;
  row.kind = MountItem::Kind::Mount;
  row.uid = mount.value(QStringLiteral("component")).toString();
  row.mount = row.uid;
  row.mountName = mount.value(QStringLiteral("name")).toString();
  row.mountJoint = mount.value(QStringLiteral("joint")).toString();
  row.text = name.isEmpty() ? row.mountName : name;
  row.icon = QStringLiteral("component");
  row.occurrence = snapshot.firstOccurrence(row.uid);
  row.colour = componentColorIndex(snapshot.components, row.uid);
  row.features = QStringList{row.mountJoint};
  for (const QJsonValue& add : mount.value(QStringLiteral("adds")).toArray()) {
    if (const QString uid = add.toString(); uid.startsWith(QLatin1Char('F'))) {
      row.features << uid;
    }
  }
  for (const QJsonValue& value : mount.value(QStringLiteral("hardware")).toArray()) {
    const QJsonObject part = value.toObject();
    for (const char* key : {"part", "joint"}) {
      if (const QString uid = part.value(QLatin1String(key)).toString(); !uid.isEmpty()) {
        row.features << uid;
      }
    }
  }
  return row;
}

MountOperation mountOperation(const DocumentSnapshot& snapshot, const QString& component) {
  MountOperation operation;
  const QJsonObject mount = mountOfComponent(snapshot, component);
  operation.key = mount.value(QStringLiteral("operation")).toString();
  if (operation.key.isEmpty()) {
    return operation;
  }
  operation.kind = mount.value(QStringLiteral("operation_kind")).toString();
  for (const QJsonValue& value : snapshot.buildMounts) {
    const QJsonObject other = value.toObject();
    if (other.value(QStringLiteral("operation")).toString() != operation.key) {
      continue;
    }
    const QString uid = other.value(QStringLiteral("component")).toString();
    if (uid == operation.key) {
      operation.name = other.value(QStringLiteral("name")).toString();
      operation.mounts.prepend(uid);
    } else {
      operation.mounts.append(uid);
    }
  }
  return operation;
}

QHash<QString, QString> firstOccurrenceNames(const DocumentSnapshot& snapshot) {
  QHash<QString, QString> shown;
  QHash<QString, QString> any;
  const std::function<void(const QVector<DocumentSnapshot::Occurrence>&, bool)> walk =
      [&](const QVector<DocumentSnapshot::Occurrence>& occurrences, bool visible) {
        for (const DocumentSnapshot::Occurrence& occurrence : occurrences) {
          const bool here = visible && occurrence.visible;
          if (!any.contains(occurrence.component)) {
            any.insert(occurrence.component, occurrence.name);
          }
          if (here && !shown.contains(occurrence.component)) {
            shown.insert(occurrence.component, occurrence.name);
          }
          walk(occurrence.children, here);
        }
      };
  walk(snapshot.occurrences, true);
  // The shown one where there is one, as DocumentSnapshot::firstOccurrence.
  for (auto it = shown.cbegin(); it != shown.cend(); ++it) {
    any.insert(it.key(), it.value());
  }
  return any;
}

QString mountCellText(const QString& name, int count) {
  return count > 1 ? QCoreApplication::translate("mitcad::TimelineStrip", "Mount %1 × %2").arg(name).arg(count)
                   : QCoreApplication::translate("mitcad::TimelineStrip", "Mount %1").arg(name);
}

QString mountCellLogName(const QString& name, int count) {
  return count > 1 ? QStringLiteral("%1 x%2").arg(name).arg(count) : name;
}

} // namespace mitcad
