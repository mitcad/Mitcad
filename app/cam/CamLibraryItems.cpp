// SPDX-License-Identifier: MIT
#include "CamLibraryItems.hpp"

#include <algorithm>
#include <exception>
#include <utility>

#include <QJsonArray>
#include <QObject>
#include <QtLogging>

#include "../mcp/LogNames.hpp"
#include "CamMachinesShared.hpp"

namespace mitcad::camlibrary {

using cammachines::text;

namespace {

// The place of a library's id as the answers name it.
QString placeOf(const QString& library) {
  return library == QStringLiteral("examples") ? QStringLiteral("mitcad") : library;
}

LibraryItem itemOf(const QString& kind, const QString& library, const QString& id, const QString& name,
                   const QJsonObject& row) {
  LibraryItem item;
  item.kind = kind;
  item.place = placeOf(library);
  item.library = library == QStringLiteral("design") ? QString() : library;
  item.id = id;
  item.name = name.isEmpty() ? id : name;
  item.readOnly = item.place == QStringLiteral("mitcad");
  item.row = row;
  return item;
}

// By place in the lists' order, then by name (the design's as it has
// them); the hidden ones marked.
QVector<LibraryItem> ordered(QVector<LibraryItem> items, const QString& kind) {
  const QStringList order{QStringLiteral("design"), QStringLiteral("project"), QStringLiteral("user"),
                          QStringLiteral("mitcad")};
  // A sub-group's items together, in the order the groups came.
  QStringList groups;
  for (const LibraryItem& item : std::as_const(items)) {
    if (!groups.contains(item.group)) {
      groups << item.group;
    }
  }
  std::stable_sort(items.begin(), items.end(), [&order, &groups](const LibraryItem& a, const LibraryItem& b) {
    if (a.place != b.place) {
      return order.indexOf(a.place) < order.indexOf(b.place);
    }
    if (a.group != b.group) {
      return groups.indexOf(a.group) < groups.indexOf(b.group);
    }
    // The design's machines in the design's order: new setups start with
    // the first.
    if (a.place == QStringLiteral("design")) {
      return false;
    }
    return QString::localeAwareCompare(a.name.toLower(), b.name.toLower()) < 0;
  });
  const QStringList hidden = hiddenItemIds(kind);
  for (LibraryItem& item : items) {
    item.hidden = canHide(item) && hidden.contains(item.id);
  }
  return items;
}

// Whether the project has the one its designs use in a user's one's place:
// a holder is known by its name (case and spaces free), a machine and a
// tool library by their id.
void markShadowed(QVector<LibraryItem>& items) {
  const auto known = [](const LibraryItem& item) {
    return item.kind == QStringLiteral("holder") ? item.name.simplified().toLower() : item.id;
  };
  for (LibraryItem& item : items) {
    item.shadowed = item.place == QStringLiteral("user") &&
                    std::any_of(items.cbegin(), items.cend(), [&item, &known](const LibraryItem& other) {
                      return other.place == QStringLiteral("project") && other.kind == item.kind &&
                             known(other) == known(item);
                    });
  }
}

QVector<LibraryItem> libraryMachines(const CamMachinesDialog::Host& host, const QString& kind) {
  QVector<LibraryItem> items;
  for (const QJsonValue& value : ask(host, {{QStringLiteral("query"), QStringLiteral("cam_library")}})
                                     .value(QStringLiteral("machines"))
                                     .toArray()) {
    const QJsonObject row = value.toObject();
    LibraryItem item = itemOf(kind, text(row, "library"), text(row, "id"), text(row, "name"), row);
    item.copy = text(row, "in_design");
    item.copyUsed = !item.copy.isEmpty();
    items.append(item);
  }
  return items;
}

QVector<LibraryItem> designMachines(const CamMachinesDialog::Host& host, const QString& kind,
                                    const QVector<LibraryItem>& libraries) {
  QVector<LibraryItem> items;
  if (!host.design) {
    return items;
  }
  for (const QJsonValue& value : ask(host, {{QStringLiteral("query"), QStringLiteral("cam_machines")}})
                                     .value(QStringLiteral("machines"))
                                     .toArray()) {
    const QJsonObject machine = value.toObject();
    LibraryItem item = itemOf(kind, QStringLiteral("design"), text(machine, "id"),
                              text(machine.value(QStringLiteral("machine")).toObject(), "name"), machine);
    const QJsonObject origin = machine.value(QStringLiteral("origin")).toObject();
    const QString from = placeOf(text(origin, "library"));
    const LibraryItem* source = findItem(libraries, from + QLatin1Char('/') + text(origin, "id"));
    if (source != nullptr) {
      item.sourcePlace = source->place;
      item.sourceName = source->name;
      // The tools that differ from the crib's: a change each.
      const QJsonObject changes = ask(host, {{QStringLiteral("query"), QStringLiteral("cam_design_tool_changes")},
                                             {QStringLiteral("machine"), item.id}});
      item.changes.compared = !changes.value(QStringLiteral("crib")).toObject().isEmpty();
      item.changes.place = source->place;
      item.changes.name = source->name;
      for (const QJsonValue& tool : changes.value(QStringLiteral("tools")).toArray()) {
        if (text(tool.toObject(), "status") == QStringLiteral("crib_changed")) {
          item.changes.changes.append(LibraryChange{
              QStringLiteral("T%1").arg(tool.toObject().value(QStringLiteral("number")).toInt()), QString(), QJsonValue()});
        }
      }
    }
    items.append(item);
  }
  return items;
}

} // namespace

QString commandKind(const LibraryItem& item) {
  return item.kind == QStringLiteral("crib") ? QStringLiteral("machine") : item.kind;
}

QJsonObject ask(const CamMachinesDialog::Host& host, QJsonObject query) {
  // cam_machines and the design's own queries take no project.
  const QString name = text(query, "query");
  if (!host.projectFolder.isEmpty() && name != QStringLiteral("cam_machines") && name != QStringLiteral("cam_setups")) {
    query.insert(QStringLiteral("project"), host.projectFolder);
  }
  try {
    return host.query(query).toObject();
  } catch (const std::exception& e) {
    qInfo().noquote() << QStringLiteral("CAM libraries: %1 not read: %2")
                             .arg(name, logname::text(QString::fromUtf8(e.what())));
    return {};
  }
}

QVector<LibraryItem> machines(const CamMachinesDialog::Host& host) {
  const QString kind = QStringLiteral("machine");
  const QVector<LibraryItem> libraries = libraryMachines(host, kind);
  QVector<LibraryItem> items = designMachines(host, kind, libraries) + libraries;
  markShadowed(items);
  return ordered(std::move(items), kind);
}

QVector<LibraryItem> tools(const CamMachinesDialog::Host& host) {
  const QString crib = QStringLiteral("crib");
  const QString cribs = QObject::tr("Tool Cribs");
  QVector<LibraryItem> items;
  const QVector<LibraryItem> libraries = libraryMachines(host, crib);
  items += designMachines(host, crib, libraries);
  for (const QJsonValue& value : ask(host, {{QStringLiteral("query"), QStringLiteral("cam_tool_libraries")}})
                                     .value(QStringLiteral("libraries"))
                                     .toArray()) {
    const QJsonObject row = value.toObject();
    LibraryItem item =
        itemOf(QStringLiteral("tool_library"), text(row, "library"), text(row, "id"), text(row, "name"), row);
    item.group = QObject::tr("Tool Libraries");
    items.append(item);
  }
  for (LibraryItem item : libraries) {
    item.group = cribs;
    items.append(item);
  }
  markShadowed(items);
  return ordered(std::move(items), QStringLiteral("machine")); // hidden with its machine
}

QVector<LibraryItem> holders(const CamMachinesDialog::Host& host) {
  const QString kind = QStringLiteral("holder");
  const QJsonObject answer =
      ask(host, {{QStringLiteral("query"), QStringLiteral("cam_holders")}, {QStringLiteral("all"), true}});
  QVector<LibraryItem> items;
  for (const QJsonValue& value : answer.value(QStringLiteral("own")).toArray()) {
    const QJsonObject row = value.toObject();
    if (text(row, "library") == QStringLiteral("design") && !host.design) {
      continue;
    }
    LibraryItem item = itemOf(kind, text(row, "library"), text(row, "id"), text(row, "name"), row);
    if (const QString source = text(row, "source_library"); !source.isEmpty()) {
      item.sourcePlace = placeOf(source);
      item.sourceName = item.name;
      item.changes.compared = true;
      item.changes.place = item.sourcePlace;
      item.changes.name = item.name;
      if (row.value(QStringLiteral("changed")).toBool()) {
        item.changes.changes.append(LibraryChange{QStringLiteral("outline"), QString(), QJsonValue()});
      }
    }
    items.append(item);
  }
  // The common ones by taper; their names are their ids.
  for (const QJsonValue& value : answer.value(QStringLiteral("holders")).toArray()) {
    const QJsonObject row = value.toObject();
    LibraryItem item = itemOf(kind, QStringLiteral("examples"), text(row, "name"), text(row, "name"), row);
    item.group = text(row, "taper");
    items.append(item);
  }
  markShadowed(items);
  return ordered(std::move(items), kind);
}

QVector<LibraryItem> fixtures(const CamMachinesDialog::Host& host) {
  const QString kind = QStringLiteral("fixture");
  QVector<LibraryItem> items;
  for (const QJsonValue& value : ask(host, {{QStringLiteral("query"), QStringLiteral("cam_fixture_library")}})
                                     .value(QStringLiteral("fixtures"))
                                     .toArray()) {
    const QJsonObject row = value.toObject();
    LibraryItem item = itemOf(kind, text(row, "library"), text(row, "name"), text(row, "name"), row);
    item.shadowed = row.value(QStringLiteral("shadowed")).toBool();
    items.append(item);
  }
  return ordered(std::move(items), kind);
}

QVector<LibraryItem> templates(const CamMachinesDialog::Host& host) {
  const QString kind = QStringLiteral("template");
  QVector<LibraryItem> items;
  for (const QJsonValue& value : ask(host, {{QStringLiteral("query"), QStringLiteral("cam_templates")}})
                                     .value(QStringLiteral("templates"))
                                     .toArray()) {
    const QJsonObject row = value.toObject();
    LibraryItem item = itemOf(kind, text(row, "library"), text(row, "id"), text(row, "name"), row);
    item.shadowed = row.value(QStringLiteral("shadowed")).toBool();
    items.append(item);
  }
  return ordered(std::move(items), kind);
}

QStringList placesOf(const CamMachinesDialog::Host& host, bool design, bool builtIn) {
  QStringList places = writablePlaces(design && host.design, !host.projectFolder.isEmpty());
  if (builtIn) {
    places << QStringLiteral("mitcad");
  }
  return places;
}

QStringList usesOf(const CamMachinesDialog::Host& host, const LibraryItem& item) {
  if (item.library.isEmpty() || item.readOnly) {
    return {};
  }
  const QJsonObject uses = ask(host, {{QStringLiteral("query"), QStringLiteral("cam_item_uses")},
                                      {QStringLiteral("kind"), commandKind(item)},
                                      {QStringLiteral("id"), item.id},
                                      {QStringLiteral("library"), item.library}});
  QStringList names;
  for (const char* where : {"design", "libraries"}) {
    for (const QJsonValue& value : uses.value(QLatin1String(where)).toArray()) {
      names << value.toString();
    }
  }
  names.removeDuplicates();
  return names;
}

} // namespace mitcad::camlibrary
