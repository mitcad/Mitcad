// SPDX-License-Identifier: MIT
#include "PathLinks.hpp"

#include <QJsonArray>

#include "CutContext.hpp"
#include "MoveTarget.hpp"

namespace mitcad::cmd {

QString pathLinkKey(const QJsonValue& path) {
  const QJsonObject object = path.toObject();
  for (const QString& key : {QStringLiteral("feature"), QStringLiteral("spatial_sketch"), QStringLiteral("sketch")}) {
    const QString uid = object.value(key).toString();
    if (!uid.isEmpty()) {
      return uid;
    }
  }
  return QString();
}

PathLinkHome pathLinkHome(const QJsonObject& components, const QJsonObject& keptLinks) {
  PathLinkHome home;
  home.component = components.value(QStringLiteral("active")).toString(QStringLiteral("C0"));
  if (!keptLinks.isEmpty()) {
    const QString target = keptLinks.constBegin().value().toObject().value(QStringLiteral("target")).toString();
    if (target.isEmpty()) {
      return home; // the links name none: written again without one
    }
    const QString placed = componentAtPath(components.value(QStringLiteral("occurrences")).toArray(), target);
    if (!placed.isEmpty()) {
      return {placed, target};
    }
  }
  home.occurrence = seenOccurrencePath(components, home.component);
  return home;
}

void addPickLinks(const Selection& items, const QString& active, const QString& home,
                  const std::function<QString(const QString&)>& componentOf, QJsonObject& datumLinks) {
  for (const SelectionItem& item : items) {
    if (item.kind != SelectKind::Feature && item.kind != SelectKind::Sketch && item.kind != SelectKind::SketchCurve) {
      continue;
    }
    const QString component = componentOf ? componentOf(item.occurrence) : QString();
    if (component.isEmpty() || component == active || datumLinks.contains(item.owner)) {
      continue;
    }
    QJsonObject link;
    if (!item.occurrence.isEmpty()) {
      link.insert(QStringLiteral("source"), item.occurrence);
    }
    if (!home.isEmpty()) {
      link.insert(QStringLiteral("target"), home);
    }
    datumLinks.insert(item.owner, link);
  }
}

bool relinkPicks(Selection& items, const QJsonObject& datumLinks) {
  bool changed = false;
  for (SelectionItem& item : items) {
    if (datumLinks.contains(item.owner)) {
      item.occurrence = datumLinks.value(item.owner).toObject().value(QStringLiteral("source")).toString();
      changed = true;
    }
  }
  return changed;
}

void addFrameLink(const QJsonObject& frame, const QJsonObject& keptLinks, QJsonObject& datumLinks) {
  if (frame.value(QStringLiteral("type")).toString() != QStringLiteral("auxiliary")) {
    return;
  }
  const QString key = pathLinkKey(frame.value(QStringLiteral("curve")));
  if (!key.isEmpty() && keptLinks.contains(key) && !datumLinks.contains(key)) {
    datumLinks.insert(key, keptLinks.value(key));
  }
}

QJsonObject keptFrame(const QJsonObject& frame, bool perpendicular, const QJsonObject& keptLinks,
                      QJsonObject& datumLinks) {
  if (!perpendicular || frame.isEmpty()) {
    return QJsonObject();
  }
  addFrameLink(frame, keptLinks, datumLinks);
  return frame;
}

} // namespace mitcad::cmd
