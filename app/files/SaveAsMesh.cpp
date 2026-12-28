// SPDX-License-Identifier: MIT
#include "SaveAsMesh.hpp"

#include <algorithm>
#include <iterator>
#include <utility>

#include <QJsonValue>
#include <QObject>
#include <QtMath>

#include "LeftOutWings.hpp"
#include "Print3d.hpp"

namespace mitcad {
namespace {

// The items once each (two faces of a body are the body); `add` gets every
// body they stand for with the occurrence of the item it came from, the
// path of the placement it stands for ("O1/O3"; a picked body's is its
// item's) and whether that placement is shown. A component picked stands
// for what is shown in it (mitcad#5366): a placement in it that is hidden
// (by the `instances`' `visible`: its body's light bulb, or an occurrence
// on its path, off) is left out and goes to `hide` (the body), unless
// nothing in the component is shown, when every placement in it is added.
// A body picked is added even when it is hidden. A wing that is only its
// structure's reference (mitcad#7196) is left out of a component that has
// other bodies and goes to `leave` (its row of `instances`), unless it is
// left out as hidden anyway.
template <typename Add, typename Hide, typename Leave>
QVector<MeshItem> walkPlacedItems(const QVector<MeshItem>& items, const QJsonArray& instances, Add add, Hide hide,
                                  Leave leave) {
  struct Placed {
    QString body;
    QString path;
    bool shown = true;
    QJsonObject reference; // its row, of such a wing
  };
  QVector<MeshItem> distinct;
  for (const MeshItem& item : items) {
    const bool seen = std::any_of(distinct.begin(), distinct.end(), [&item](const MeshItem& other) {
      return other.kind == item.kind && other.uid == item.uid && other.occurrence == item.occurrence;
    });
    if (seen) {
      continue;
    }
    distinct << item;
    if (item.kind == MeshItem::Kind::Body) {
      add(item.uid, item.occurrence, item.occurrence, true);
      continue;
    }
    // A component's bodies: those placed in its occurrence and in the
    // occurrences in it; the root's, every body.
    QVector<Placed> inside;
    for (const QJsonValue& value : instances) {
      const QJsonObject instance = value.toObject();
      QStringList path;
      for (const QJsonValue& uid : instance.value(QStringLiteral("path")).toArray()) {
        path << uid.toString();
      }
      const QString placed = path.join(QLatin1Char('/'));
      if (item.occurrence.isEmpty() || placed == item.occurrence ||
          placed.startsWith(item.occurrence + QLatin1Char('/'))) {
        const bool shown = instance.value(QStringLiteral("visible")).toBool(true);
        inside.append(Placed{instance.value(QStringLiteral("body")).toString(), placed, shown,
                             instance.value(QStringLiteral("reference")).toBool() ? instance : QJsonObject()});
      }
    }
    const auto isReference = [](const Placed& placed) { return !placed.reference.isEmpty(); };
    QVector<Placed> references;
    if (!std::all_of(inside.cbegin(), inside.cend(), isReference)) {
      std::copy_if(inside.cbegin(), inside.cend(), std::back_inserter(references), isReference);
      inside.erase(std::remove_if(inside.begin(), inside.end(), isReference), inside.end());
    }
    const bool anyShown =
        std::any_of(inside.cbegin(), inside.cend(), [](const Placed& placed) { return placed.shown; });
    for (const Placed& placed : std::as_const(inside)) {
      if (placed.shown || !anyShown) {
        add(placed.body, item.occurrence, placed.path, placed.shown);
      } else {
        hide(placed.body);
      }
    }
    for (const Placed& placed : std::as_const(references)) {
      if (placed.shown || !anyShown) {
        leave(placed.reference);
      }
    }
  }
  return distinct;
}

// No use for the wings left out as references.
void ignoreReference(const QJsonObject& /*instance*/) {}

// walkPlacedItems for the bodies and the items' occurrences alone.
template <typename Add, typename Hide>
QVector<MeshItem> walkMeshItems(const QVector<MeshItem>& items, const QJsonArray& instances, Add add, Hide hide) {
  return walkPlacedItems(
      items, instances,
      [&add](const QString& body, const QString& occurrence, const QString& /*placed*/, bool /*shown*/) {
        add(body, occurrence);
      },
      hide, ignoreReference);
}

// No use for the bodies left out as hidden.
void ignoreHidden(const QString& /*body*/) {}

} // namespace

QStringList meshItemsBodies(const QVector<MeshItem>& items, const QJsonArray& instances) {
  QStringList found;
  walkMeshItems(
      items, instances,
      [&found](const QString& body, const QString& /*occurrence*/) {
        if (!body.isEmpty() && !found.contains(body)) {
          found << body;
        }
      },
      ignoreHidden);
  return found;
}

QStringList meshItemsReferences(const QVector<MeshItem>& items, const QJsonArray& instances) {
  QJsonArray left;
  walkPlacedItems(
      items, instances,
      [](const QString& /*body*/, const QString& /*occurrence*/, const QString& /*placed*/, bool /*shown*/) {},
      ignoreHidden, [&left](const QJsonObject& instance) { left.append(instance); });
  return leftOutWings(left, meshItemsBodies(items, instances));
}

QJsonObject meshItemsOccurrences(const QVector<MeshItem>& items, const QJsonArray& instances) {
  // Each body's picks by the item's occurrence: the placements they stand
  // for, the shown ones and all of them.
  struct Pick {
    QString occurrence;
    QStringList shown;
    QStringList all;
  };
  QStringList order;
  QHash<QString, QVector<Pick>> picks;
  walkPlacedItems(items, instances,
                  [&order, &picks](const QString& body, const QString& occurrence, const QString& placed, bool shown) {
                    if (body.isEmpty()) {
                      return;
                    }
                    if (!order.contains(body)) {
                      order << body;
                    }
                    QVector<Pick>& mine = picks[body];
                    auto pick = std::find_if(mine.begin(), mine.end(),
                                             [&occurrence](const Pick& p) { return p.occurrence == occurrence; });
                    if (pick == mine.end()) {
                      mine.append(Pick{occurrence, QStringList(), QStringList()});
                      pick = mine.end() - 1;
                    }
                    if (!pick->all.contains(placed)) {
                      pick->all << placed;
                    }
                    if (shown && !pick->shown.contains(placed)) {
                      pick->shown << placed;
                    }
                  },
                  ignoreHidden, ignoreReference);
  QJsonObject out;
  for (const QString& body : std::as_const(order)) {
    QStringList paths;
    bool root = false;
    for (const Pick& pick : picks.value(body)) {
      if (pick.occurrence.isEmpty()) {
        root = true;
        break;
      }
      const QStringList& written = pick.shown.isEmpty() ? pick.all : pick.shown;
      for (const QString& path : written) {
        if (!paths.contains(path)) {
          paths << path;
        }
      }
    }
    if (!root && !paths.isEmpty()) {
      out.insert(body, QJsonArray::fromStringList(paths));
    }
  }
  return out;
}

void insertSelectedBodies(QJsonObject& command, const QStringList& bodies, const QJsonObject& occurrences,
                          const QStringList& components) {
  command.insert(QStringLiteral("bodies"), QJsonArray::fromStringList(bodies));
  const bool component = command.value(QStringLiteral("coordinates")).toString() == QStringLiteral("component");
  const bool plates = command.contains(QStringLiteral("plates")) || command.contains(QStringLiteral("plate"));
  if (occurrences.isEmpty() || component || plates) {
    return;
  }
  command.insert(QStringLiteral("occurrences"), occurrences);
  const bool onBed = command.value(QStringLiteral("on_bed")).toBool() &&
                     command.value(QStringLiteral("format")).toString() == QStringLiteral("3mf");
  QStringList whole;
  for (const QString& path : components) {
    if (!path.isEmpty() && !whole.contains(path)) {
      whole << path;
    }
  }
  if (onBed && !whole.isEmpty()) {
    command.insert(QStringLiteral("whole"), QJsonArray::fromStringList(whole));
  }
}

MeshPlan planSaveAsMesh(const QVector<MeshItem>& items, const QJsonArray& instances,
                        const QHash<QString, MeshBody>& bodies, const QHash<QString, QString>& components,
                        const QString& design) {
  MeshPlan plan;
  // Every body the items stand for with the occurrences it came from.
  QStringList found;
  QHash<QString, QStringList> from;
  // The bodies a component picked holds only where they are hidden.
  QStringList hidden;
  const QVector<MeshItem> distinct = walkMeshItems(
      items, instances,
      [&found, &from](const QString& body, const QString& occurrence) {
        if (!found.contains(body)) {
          found << body;
        }
        if (!from[body].contains(occurrence)) {
          from[body] << occurrence;
        }
      },
      [&hidden](const QString& body) {
        if (!hidden.contains(body)) {
          hidden << body;
        }
      });
  for (const QString& uid : std::as_const(hidden)) {
    const auto body = bodies.constFind(uid);
    if (body != bodies.constEnd() && !found.contains(uid)) {
      plan.hidden << body->name;
    }
  }
  plan.references = meshItemsReferences(distinct, instances);
  QStringList paths;
  for (const MeshItem& item : std::as_const(distinct)) {
    if (!paths.contains(item.occurrence)) {
      paths << item.occurrence;
    }
  }
  if (paths.size() == 1) {
    plan.occurrence = paths.first();
  }
  for (const QString& uid : std::as_const(found)) {
    const auto body = bodies.constFind(uid);
    if (body == bodies.constEnd()) {
      continue;
    }
    if (!body->printable) {
      plan.skipped << body->name;
      continue;
    }
    plan.bodies << uid;
    plan.names << body->name;
    const QStringList& mine = from[uid];
    plan.occurrences << (mine.size() == 1 ? mine.first() : QString());
  }

  // One body: its name; one component: its name; else the design's.
  QHash<QString, QString> bodyNames;
  for (auto body = bodies.constBegin(); body != bodies.constEnd(); ++body) {
    bodyNames.insert(body.key(), body.value().name);
  }
  plan.name = meshItemsName(distinct, bodyNames, components, design);

  if (plan.bodies.isEmpty()) {
    plan.blocked = found.isEmpty() ? QObject::tr("There are no bodies to save")
                                   : QObject::tr("Surface and empty bodies are not saved as meshes");
  }
  QString bedError;
  bool bed = false;
  for (const QString& uid : std::as_const(plan.bodies)) {
    const MeshBody body = bodies.value(uid);
    bed = bed || body.bedFace;
    if (bedError.isEmpty() && !body.bedError.isEmpty()) {
      bedError = QStringLiteral("%1: %2").arg(body.name, body.bedError);
    }
  }
  if (!bed) {
    plan.bedBlocked = !bedError.isEmpty() ? bedError : QObject::tr("No body has a print bed face");
  }
  return plan;
}

QString meshItemsName(const QVector<MeshItem>& items, const QHash<QString, QString>& bodyNames,
                      const QHash<QString, QString>& components, const QString& design) {
  QVector<MeshItem> distinct;
  for (const MeshItem& item : items) {
    const bool seen = std::any_of(distinct.begin(), distinct.end(), [&item](const MeshItem& other) {
      return other.kind == item.kind && other.uid == item.uid && other.occurrence == item.occurrence;
    });
    if (!seen) {
      distinct << item;
    }
  }
  QString name = design;
  if (distinct.size() == 1) {
    const MeshItem& item = distinct.first();
    if (item.kind == MeshItem::Kind::Body) {
      name = bodyNames.value(item.uid);
    } else if (!item.occurrence.isEmpty()) {
      name = components.value(item.uid, design);
    }
  }
  return name.trimmed().isEmpty() ? design : name;
}

QStringList meshFileNames(const MeshPlan& plan, bool perBody, const QString& extension) {
  if (perBody) {
    return printFileNames(plan.names, extension);
  }
  return {safeFileName(plan.name) + QLatin1Char('.') + extension};
}

QString SaveMeshOptions::describe() const {
  QString refined = refinement;
  if (refinement == QStringLiteral("custom")) {
    refined += QStringLiteral(" %1 mm %2 deg").arg(deviation).arg(angle);
    refined += maxEdge > 0.0 ? QStringLiteral(" %1 mm").arg(maxEdge) : QStringLiteral(" no edge limit");
  }
  return QStringLiteral("%1, %2, %3, %4%5")
      .arg(format + (format == QStringLiteral("stl") ? (ascii ? QStringLiteral(" ascii") : QStringLiteral(" binary"))
                                                      : QString()),
           unit, perBody ? QStringLiteral("a file per body") : QStringLiteral("one file"), refined,
           onBed ? QStringLiteral(", on bed") : QString());
}

QJsonObject meshExportCommand(const QString& path, const QStringList& bodies, const QString& occurrence,
                              const SaveMeshOptions& options, const QJsonObject& colors) {
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("export")},
                      {QStringLiteral("path"), path},
                      {QStringLiteral("format"), options.format},
                      {QStringLiteral("bodies"), QJsonArray::fromStringList(bodies)},
                      {QStringLiteral("unit"), options.unit}};
  if (options.refinement == QStringLiteral("custom")) {
    QJsonObject refinement{{QStringLiteral("deviation"), options.deviation},
                           {QStringLiteral("angle"), qDegreesToRadians(options.angle)}};
    if (options.maxEdge > 0.0) {
      refinement.insert(QStringLiteral("max_edge"), options.maxEdge);
    }
    command.insert(QStringLiteral("refinement"), refinement);
  } else {
    command.insert(QStringLiteral("refinement"), options.refinement);
  }
  if (options.format == QStringLiteral("stl")) {
    command.insert(QStringLiteral("ascii"), options.ascii);
  } else if (!colors.isEmpty()) {
    // The colours the view shows (3MF, OBJ).
    command.insert(QStringLiteral("colors"), colors);
  }
  if (!occurrence.isEmpty()) {
    command.insert(QStringLiteral("occurrence"), occurrence);
  }
  if (options.onBed) {
    command.insert(QStringLiteral("on_bed"), true);
  }
  return command;
}

} // namespace mitcad
