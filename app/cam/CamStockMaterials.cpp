// SPDX-License-Identifier: MIT
#include "CamStockMaterials.hpp"

#include <algorithm>

#include <QCoreApplication>
#include <QLatin1String>

#include "../framework/Appearances.hpp"
#include "../print/SlicerMaterialRows.hpp"
#include "CuttingGroups.hpp"

namespace mitcad::cam {
namespace {

QString textOf(const QJsonObject& object, const char* key) { return object.value(QLatin1String(key)).toString(); }

// The id the design names the item by (LibraryItem::designId, here without
// PrintLibrary.cpp's widgets); empty for a library's not in the design.
QString designIdOf(const LibraryItem& item) {
  if (!item.inDesign.isEmpty()) {
    return item.inDesign;
  }
  return item.place == QStringLiteral("design") || item.library.isEmpty() ? item.id : QString();
}

// A key's part after the place: the item's id.
QString idOfKey(const QString& key) { return key.section(QLatin1Char('/'), 1); }

const StockMaterial* withValue(const QVector<StockMaterial>& materials, const QString& value) {
  const auto found = std::find_if(materials.begin(), materials.end(),
                                  [&value](const StockMaterial& material) { return material.value == value; });
  return found == materials.end() ? nullptr : &*found;
}

// The design's material with the id: its own, a library's copy, or a
// built-in one.
const StockMaterial* inDesign(const QVector<StockMaterial>& materials, const QString& id) {
  const auto found = std::find_if(materials.begin(), materials.end(), [&id](const StockMaterial& material) {
    return material.library.isEmpty() && material.id == id;
  });
  return found == materials.end() ? nullptr : &*found;
}

// The built-in material a cutting group's word means.
QString materialOfGroup(const QString& word, const QJsonObject& cuttingData) {
  for (const QJsonValue& value : cuttingData.value(QStringLiteral("materials")).toArray()) {
    if (textOf(value.toObject(), "material") == word) {
      return textOf(value.toObject(), "design_material");
    }
  }
  return {};
}

} // namespace

QString stockFromBody() { return QStringLiteral("from_body"); }

QVector<StockMaterial> stockMaterials(const QVector<LibraryItem>& items) {
  QVector<StockMaterial> materials;
  for (const MaterialPickerRow& row : materialPickerRows(items, false)) {
    const auto item =
        std::find_if(items.begin(), items.end(), [&row](const LibraryItem& each) { return each.key() == row.key; });
    if (item == items.end()) {
      continue;
    }
    const QString group = textOf(item->row.value(QStringLiteral("item"))
                                     .toObject()
                                     .value(QStringLiteral("machining"))
                                     .toObject(),
                                 "group");
    if (group.isEmpty() && item->place == QStringLiteral("mitcad")) {
      continue; // not machined
    }
    const QString design = designIdOf(*item);
    materials.append(StockMaterial{row.key, design.isEmpty() ? item->id : design,
                                   design.isEmpty() ? item->library : QString(), row.name, row.heading, group,
                                   row.color});
  }
  return materials;
}

QJsonArray stockMaterialsJson(const QVector<StockMaterial>& materials) {
  QJsonArray json;
  for (const StockMaterial& material : materials) {
    json.append(QJsonObject{{QStringLiteral("value"), material.value},
                            {QStringLiteral("id"), material.id},
                            {QStringLiteral("library"), material.library},
                            {QStringLiteral("name"), material.name},
                            {QStringLiteral("heading"), material.heading},
                            {QStringLiteral("group"), material.group},
                            {QStringLiteral("color"), material.color.isValid() ? material.color.name() : QString()}});
  }
  return json;
}

QVector<StockMaterial> stockMaterialsOf(const QJsonArray& json) {
  QVector<StockMaterial> materials;
  for (const QJsonValue& value : json) {
    const QJsonObject row = value.toObject();
    const QString color = textOf(row, "color");
    materials.append(StockMaterial{textOf(row, "value"), textOf(row, "id"), textOf(row, "library"),
                                   textOf(row, "name"), textOf(row, "heading"), textOf(row, "group"),
                                   color.isEmpty() ? QColor() : QColor(color)});
  }
  return materials;
}

QVector<StockMaterial> shopMaterialsFirst(const QVector<StockMaterial>& materials, const QJsonObject& cuttingData,
                                          bool router) {
  const QString heading =
      router ? QCoreApplication::translate("mitcad::MainWindow", "Your shop's materials for routers")
             : QCoreApplication::translate("mitcad::MainWindow", "Your shop's materials for mills");
  QVector<StockMaterial> ordered;
  const QJsonArray list =
      cuttingData.value(router ? QStringLiteral("router_materials") : QStringLiteral("mill_materials")).toArray();
  for (const QJsonValue& word : list) {
    // The group's own material; one of the design that took its place and
    // cuts otherwise is not the shop's.
    const StockMaterial* found = inDesign(materials, materialOfGroup(word.toString(), cuttingData));
    if (found != nullptr && found->group == word.toString() && withValue(ordered, found->value) == nullptr) {
      StockMaterial row = *found;
      row.heading = heading;
      ordered.append(row);
    }
  }
  const qsizetype shop = ordered.size();
  for (const StockMaterial& material : materials) {
    if (std::none_of(ordered.begin(), ordered.begin() + shop,
                     [&material](const StockMaterial& row) { return row.value == material.value; })) {
      ordered.append(material);
    }
  }
  return ordered;
}

QString stockValue(const QJsonValue& given, const QVector<StockMaterial>& materials) {
  if (given.isString()) {
    return given.toString(); // a cutting group's word
  }
  const QJsonObject choice = given.toObject();
  if (textOf(choice, "from") == QStringLiteral("body")) {
    return stockFromBody();
  }
  const QString id = textOf(choice, "material");
  if (id.isEmpty()) {
    return {};
  }
  const StockMaterial* found = inDesign(materials, id);
  return found != nullptr ? found->value : QStringLiteral("design/") + id;
}

QString madeStockValue(const QString& made, const QVector<StockMaterial>& materials, const QJsonObject& cuttingData) {
  if (made.isEmpty() || made == stockFromBody()) {
    return made;
  }
  if (!made.contains(QLatin1Char('/'))) {
    const QString id = materialOfGroup(made, cuttingData);
    const StockMaterial* found = id.isEmpty() ? nullptr : inDesign(materials, id);
    return found != nullptr && found->group == made ? found->value : QString();
  }
  if (withValue(materials, made) != nullptr) {
    return made;
  }
  // A built-in one that is the design's here.
  const StockMaterial* found =
      made.startsWith(QStringLiteral("mitcad/")) ? inDesign(materials, idOfKey(made)) : nullptr;
  return found != nullptr ? found->value : QString();
}

QJsonValue stockField(const QString& value, const QVector<StockMaterial>& materials, QString* library) {
  if (library != nullptr) {
    library->clear();
  }
  if (value.isEmpty()) {
    return QJsonValue(QJsonValue::Null);
  }
  if (value == stockFromBody()) {
    return QJsonObject{{QStringLiteral("from"), QStringLiteral("body")}};
  }
  if (!value.contains(QLatin1Char('/'))) {
    return value; // a cutting group's word
  }
  const StockMaterial* found = withValue(materials, value);
  if (found != nullptr && library != nullptr) {
    *library = found->library;
  }
  return QJsonObject{{QStringLiteral("material"), found != nullptr ? found->id : idOfKey(value)}};
}

QString stockName(const QJsonObject& now) { return shownMaterialName(textOf(now, "id"), textOf(now, "name")); }

QString fromBodyText(const QJsonObject& now) {
  const bool fromBody = textOf(now, "from") == QStringLiteral("body");
  const QString name = stockName(fromBody ? now : now.value(QStringLiteral("body_material")).toObject());
  return name.isEmpty() ? QCoreApplication::translate("Choice", "From Body")
                        : QCoreApplication::translate("mitcad::MainWindow", "From Body (%1)").arg(name);
}

QString stockLine(const QJsonObject& now) {
  const QString name = stockName(now);
  if (name.isEmpty()) {
    return {};
  }
  const QString owner = textOf(now, "owner");
  const QString source = textOf(now, "source");
  QString line;
  if (source == QStringLiteral("design")) {
    line = QCoreApplication::translate("mitcad::MainWindow", "%1, the material of the design").arg(name);
  } else if (source == QStringLiteral("component")) {
    line = QCoreApplication::translate("mitcad::MainWindow", "%1 from the component %2").arg(name, owner);
  } else if (!source.isEmpty()) {
    line = QCoreApplication::translate("mitcad::MainWindow", "%1 from %2").arg(name, owner);
  } else {
    line = QCoreApplication::translate("mitcad::MainWindow", "%1, picked by hand").arg(name);
  }
  // What it cuts like when that has another name.
  const QString group = textOf(now, "group");
  if (const QString like = cuttingGroupName(group);
      !group.isEmpty() && like.compare(name, Qt::CaseInsensitive) != 0) {
    line = QCoreApplication::translate("mitcad::MainWindow", "%1, cut as %2").arg(line, like);
  }
  if (now.value(QStringLiteral("own_numbers")).toBool()) {
    line = QCoreApplication::translate("mitcad::MainWindow", "%1, with cutting values of its own").arg(line);
  }
  return line;
}

} // namespace mitcad::cam
