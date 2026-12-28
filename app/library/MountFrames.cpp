// SPDX-License-Identifier: MIT
#include "MountFrames.hpp"

#include <QSet>
#include <QStringList>

namespace mitcad {

QVector<MountFrameInfo> mountFramesOf(const QJsonValue& mounts) {
  QVector<MountFrameInfo> frames;
  QSet<QString> seen;
  for (const QJsonValue& value : mounts.toArray()) {
    const QJsonObject entry = value.toObject();
    MountFrameInfo frame;
    frame.name = entry.value(QStringLiteral("name")).toString();
    if (frame.name.isEmpty() || seen.contains(frame.name)) {
      continue;
    }
    seen.insert(frame.name);
    const QString kind = entry.value(QStringLiteral("kind")).toString();
    if (!kind.isEmpty()) {
      frame.kind = kind;
    }
    const QString joint = entry.value(QStringLiteral("joint")).toString();
    if (!joint.isEmpty()) {
      frame.joint = joint;
    }
    frame.raw = entry;
    frames.append(frame);
  }
  return frames;
}

QString mountJointText(const QString& joint) {
  if (joint == QStringLiteral("planar")) {
    return QStringLiteral("free on the face");
  }
  if (joint == QStringLiteral("revolute")) {
    return QStringLiteral("turns");
  }
  if (joint == QStringLiteral("cylindrical")) {
    return QStringLiteral("turns and slides");
  }
  if (joint == QStringLiteral("slider")) {
    return QStringLiteral("slides");
  }
  return QStringLiteral("fixed");
}

QString mountKindText(const QString& kind) {
  if (kind == QStringLiteral("shaft")) {
    return QStringLiteral("into a hole");
  }
  if (kind == QStringLiteral("hole")) {
    return QStringLiteral("onto a shaft");
  }
  if (kind == QStringLiteral("grid")) {
    return QStringLiteral("a grid");
  }
  if (kind == QStringLiteral("foot")) {
    return QStringLiteral("on a grid");
  }
  return QStringLiteral("on a face");
}

QString mountFrameWords(const QString& name) {
  QString words = name;
  words.replace(QLatin1Char('_'), QLatin1Char(' ')).replace(QLatin1Char('-'), QLatin1Char(' '));
  words = words.simplified();
  bool starts = true;
  for (QChar& letter : words) {
    if (starts) {
      letter = letter.toUpper();
    }
    starts = letter == QLatin1Char(' ');
  }
  return words.isEmpty() ? name : words;
}

QString mountOriginWords(const QString& name) {
  const QString prefix = QStringLiteral("mount:");
  return name.startsWith(prefix) && name.size() > prefix.size() ? mountFrameWords(name.mid(prefix.size())) : name;
}

QString mountFrameLabel(const MountFrameInfo& frame) {
  return QStringLiteral("%1 (%2, %3)")
      .arg(mountFrameWords(frame.name), mountKindText(frame.kind), mountJointText(frame.joint));
}

QString mountFrameLog(const MountFrameInfo& frame) {
  return QStringLiteral("%1 (%2, %3)").arg(frame.name, mountKindText(frame.kind), mountJointText(frame.joint));
}

bool mountSizeByHand(const QJsonObject& sizes, const QString& frame, const QStringList& byHand) {
  const QJsonArray options = sizes.value(frame).toObject().value(QStringLiteral("options")).toArray();
  if (options.isEmpty()) {
    return byHand.contains(QLatin1String(kRowByName));
  }
  for (const QJsonValue& option : options) {
    if (byHand.contains(option.toString())) {
      return true;
    }
  }
  return false;
}

bool mountSizeFollows(const QJsonObject& sizes, const QString& frame, const QStringList& byHand) {
  return sizes.contains(frame) && !mountSizeByHand(sizes, frame, byHand);
}

QStringList mountSizesKept(const QJsonObject& sizes, const QStringList& byHand) {
  QStringList kept;
  for (auto it = sizes.constBegin(); it != sizes.constEnd(); ++it) {
    if (mountSizeByHand(sizes, it.key(), byHand)) {
      kept << it.key();
    }
  }
  return kept;
}

bool mountTakesAxes(const QString& kind) { return kind == QStringLiteral("hole") || kind == QStringLiteral("shaft"); }

QString mountCellsText(const QJsonArray& cells) {
  QStringList parts;
  for (const QJsonValue& value : cells) {
    const QJsonArray cell = value.toArray();
    if (cell.size() == 2) {
      parts << QStringLiteral("(%1, %2)").arg(cell[0].toInt()).arg(cell[1].toInt());
    }
  }
  if (parts.size() < 2) {
    return parts.join(QString());
  }
  const QString last = parts.takeLast();
  return parts.join(QStringLiteral(", ")) + QStringLiteral(" and ") + last;
}

namespace {

// Adds a system's name once, case aside.
void addSystem(QStringList& systems, const QString& name) {
  const QString trimmed = name.trimmed();
  if (trimmed.isEmpty()) {
    return;
  }
  for (const QString& known : systems) {
    if (known.compare(trimmed, Qt::CaseInsensitive) == 0) {
      return;
    }
  }
  systems << trimmed;
}

} // namespace

bool insertPlacesByFrames(const QJsonValue& mounts) { return !mountFramesOf(mounts).isEmpty(); }

QStringList mountSystemsOf(const QJsonValue& mounts) {
  QStringList systems;
  for (const QJsonValue& value : mounts.toArray()) {
    const QJsonObject entry = value.toObject();
    addSystem(systems, entry.value(QStringLiteral("system")).toString());
    for (const QJsonValue& one : entry.value(QStringLiteral("systems")).toArray()) {
      addSystem(systems, one.toString());
    }
    for (const QJsonValue& one : entry.value(QStringLiteral("system_options")).toArray()) {
      addSystem(systems, one.toString());
    }
  }
  return systems;
}

QString pickerSystems(const QString& buildSystems, const QStringList& mountSystems) {
  QStringList systems;
  for (const QString& one : buildSystems.split(QStringLiteral(", "), Qt::SkipEmptyParts)) {
    addSystem(systems, one);
  }
  for (const QString& one : mountSystems) {
    addSystem(systems, one);
  }
  return systems.join(QStringLiteral(", "));
}

bool systemChoiceShows(const QString& systems, const QString& chosen) {
  if (chosen.isEmpty()) {
    return true;
  }
  const QStringList listed = systems.split(QStringLiteral(", "), Qt::SkipEmptyParts);
  if (listed.isEmpty()) {
    return true;
  }
  for (const QString& one : listed) {
    if (one.trimmed().compare(chosen.trimmed(), Qt::CaseInsensitive) == 0) {
      return true;
    }
  }
  return false;
}

QVector<DesignPartInfo> designPartsOf(const QJsonValue& parts) {
  QVector<DesignPartInfo> out;
  QSet<QString> seen;
  for (const QJsonValue& value : parts.toArray()) {
    const QJsonObject entry = value.toObject();
    DesignPartInfo part;
    part.id = entry.value(QStringLiteral("id")).toString();
    if (part.id.isEmpty() || seen.contains(part.id)) {
      continue;
    }
    seen.insert(part.id);
    part.name = entry.value(QStringLiteral("name")).toString().trimmed();
    if (part.name.isEmpty()) {
      part.name = part.id;
    }
    for (const QJsonValue& frame : entry.value(QStringLiteral("frames")).toArray()) {
      part.frames << frame.toString();
    }
    out.append(part);
  }
  return out;
}

QJsonArray partMounts(const QJsonArray& mounts, const DesignPartInfo& part) {
  QJsonArray own;
  for (const QJsonValue& value : mounts) {
    if (part.frames.contains(value.toObject().value(QStringLiteral("name")).toString())) {
      own.append(value);
    }
  }
  return own;
}

} // namespace mitcad
