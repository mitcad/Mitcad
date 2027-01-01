// SPDX-License-Identifier: MIT
// A setup's Stock Material in the panels (mitcad#7215,
// cam/CamStockMaterials.hpp): the materials offered and their order with the
// shop's list first, the values a setup, a made default and a command have
// for one, and what the line under it says.
#include "UnitTests.hpp"
#include "cam/CamStockMaterials.hpp"
#include "cam/CuttingGroups.hpp"

#include <cstdio>

#include <QJsonArray>
#include <QJsonObject>
#include <QString>
#include <QStringList>
#include <QVector>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "cam_stock_materials.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::LibraryItem;
using mitcad::cam::StockMaterial;

// A row of the `library_items` query as the app reads it.
LibraryItem item(const char* place, const char* id, const char* name, const char* group, const char* library = "",
                 const char* inDesign = "") {
  LibraryItem made;
  made.kind = QStringLiteral("material");
  made.place = QString::fromLatin1(place);
  made.id = QString::fromLatin1(id);
  made.name = QString::fromLatin1(name);
  made.library = QString::fromLatin1(library);
  made.inDesign = QString::fromLatin1(inDesign);
  QJsonObject fields;
  if (*group != '\0') {
    fields.insert(QStringLiteral("machining"), QJsonObject{{QStringLiteral("group"), QString::fromLatin1(group)}});
  }
  made.row = QJsonObject{{QStringLiteral("item"), fields}};
  return made;
}

// Built-in ones (glass is not machined), one of the design's own without
// cutting values, a library's with a copy in the design and one without.
QVector<StockMaterial> materials() {
  return mitcad::cam::stockMaterials({
      item("mitcad", "steel_1040", "Steel 1040", "steel_1040"),
      item("mitcad", "aluminum", "Aluminum", "aluminium_6061"),
      item("mitcad", "glass", "Glass", ""),
      item("mitcad", "wood_pine", "Wood - Pine", "softwood"),
      item("design", "custom1", "Shop Alloy", ""),
      item("user", "shop-steel", "Shop Steel", "steel_4140", "user", "custom2"),
      item("user", "shop-brass", "Shop Brass", "brass_c360", "user"),
  });
}

// The `cam_cutting_data` answer, as far as the picker reads it.
QJsonObject cuttingData() {
  const auto row = [](const char* group, const char* material) {
    return QJsonObject{{QStringLiteral("material"), QString::fromLatin1(group)},
                       {QStringLiteral("design_material"), QString::fromLatin1(material)}};
  };
  return {{QStringLiteral("mill_materials"), QJsonArray{QStringLiteral("aluminium_6061"), QStringLiteral("steel_1040"),
                                                        QStringLiteral("brass_c360")}},
          {QStringLiteral("router_materials"), QJsonArray{QStringLiteral("softwood")}},
          {QStringLiteral("materials"),
           QJsonArray{row("steel_1040", "steel_1040"), row("aluminium_6061", "aluminum"), row("softwood", "wood_pine"),
                      row("brass_c360", "brass")}}};
}

QStringList listed(const QVector<StockMaterial>& rows) {
  QStringList names;
  for (const StockMaterial& row : rows) {
    names << QStringLiteral("%1 | %2").arg(row.heading, row.name);
  }
  return names;
}

void offered() {
  const QVector<StockMaterial> all = materials();
  const QStringList expected{
      QStringLiteral("This design | Shop Alloy"), QStringLiteral("This design | Shop Steel"),
      QStringLiteral("My library | Shop Brass"),  QStringLiteral("Built-in | Steel 1040"),
      QStringLiteral("Built-in | Aluminum"),      QStringLiteral("Built-in | Wood - Pine"),
  };
  CHECK(listed(all) == expected);
  // Kept in the panel's state as JSON.
  CHECK(listed(mitcad::cam::stockMaterialsOf(mitcad::cam::stockMaterialsJson(all))) == expected);

  // The shop's list for a mill first, in its order; what it names and the
  // libraries do not have (brass here) is left out, and nothing is twice.
  const QStringList mill{
      QStringLiteral("Your shop's materials for mills | Aluminum"),
      QStringLiteral("Your shop's materials for mills | Steel 1040"),
      QStringLiteral("This design | Shop Alloy"),
      QStringLiteral("This design | Shop Steel"),
      QStringLiteral("My library | Shop Brass"),
      QStringLiteral("Built-in | Wood - Pine"),
  };
  CHECK(listed(mitcad::cam::shopMaterialsFirst(all, cuttingData(), false)) == mill);
  CHECK(listed(mitcad::cam::shopMaterialsFirst(all, cuttingData(), true)).first() ==
        QStringLiteral("Your shop's materials for routers | Wood - Pine"));

  // A material of the design that took a built-in's place and is cut
  // otherwise is not the shop's.
  const QVector<StockMaterial> replaced =
      mitcad::cam::stockMaterials({item("design", "aluminum", "Aluminum", "aluminium_7075")});
  CHECK(listed(mitcad::cam::shopMaterialsFirst(replaced, cuttingData(), false)) ==
        QStringList{QStringLiteral("This design | Aluminum")});

  // A router whose shop's list is plastic alone (mitcad#8010): both woods and
  // the metal stay on offer below it.
  const QVector<StockMaterial> builtIn = mitcad::cam::stockMaterials({
      item("mitcad", "aluminum", "Aluminum", "aluminium_6061"),
      item("mitcad", "pom", "POM", "plastic"),
      item("mitcad", "wood_pine", "Wood - Pine", "softwood"),
      item("mitcad", "wood_oak", "Wood - Oak", "hardwood"),
  });
  const QJsonObject plasticAlone{
      {QStringLiteral("router_materials"), QJsonArray{QStringLiteral("plastic")}},
      {QStringLiteral("materials"), QJsonArray{QJsonObject{{QStringLiteral("material"), QStringLiteral("plastic")},
                                                           {QStringLiteral("design_material"), QStringLiteral("pom")}}}}};
  const QStringList plasticFirst{
      QStringLiteral("Your shop's materials for routers | POM"),
      QStringLiteral("Built-in | Aluminum"),
      QStringLiteral("Built-in | Wood - Pine"),
      QStringLiteral("Built-in | Wood - Oak"),
  };
  CHECK(listed(mitcad::cam::shopMaterialsFirst(builtIn, plasticAlone, true)) == plasticFirst);
  // Without the shop's lists (they could not be read) every material all the
  // same.
  CHECK(listed(mitcad::cam::shopMaterialsFirst(builtIn, QJsonObject(), true)) == listed(builtIn));
}

void values() {
  const QVector<StockMaterial> all = materials();
  const auto of = [](const char* id) { return QJsonObject{{QStringLiteral("material"), QString::fromLatin1(id)}}; };
  // A setup's own.
  CHECK(mitcad::cam::stockValue(QJsonObject{{QStringLiteral("from"), QStringLiteral("body")}}, all) ==
        mitcad::cam::stockFromBody());
  CHECK(mitcad::cam::stockValue(of("aluminum"), all) == QStringLiteral("mitcad/aluminum"));
  CHECK(mitcad::cam::stockValue(of("custom2"), all) == QStringLiteral("user/shop-steel"));
  CHECK(mitcad::cam::stockValue(of("gone"), all) == QStringLiteral("design/gone"));
  CHECK(mitcad::cam::stockValue(QStringLiteral("mdf"), all) == QStringLiteral("mdf"));
  CHECK(mitcad::cam::stockValue(QJsonValue(), all).isEmpty());
  // And back in a command: a library's one is named with its library.
  QString library;
  CHECK(mitcad::cam::stockField(QStringLiteral("mitcad/aluminum"), all, &library) == QJsonValue(of("aluminum")));
  CHECK(library.isEmpty());
  CHECK(mitcad::cam::stockField(QStringLiteral("user/shop-steel"), all, &library) == QJsonValue(of("custom2")));
  CHECK(library.isEmpty());
  CHECK(mitcad::cam::stockField(QStringLiteral("user/shop-brass"), all, &library) == QJsonValue(of("shop-brass")));
  CHECK(library == QStringLiteral("user"));
  CHECK(mitcad::cam::stockField(mitcad::cam::stockFromBody(), all, &library) ==
        QJsonValue(QJsonObject{{QStringLiteral("from"), QStringLiteral("body")}}));
  CHECK(library.isEmpty());
  CHECK(mitcad::cam::stockField(QStringLiteral("mdf"), all, nullptr) == QJsonValue(QStringLiteral("mdf")));
  CHECK(mitcad::cam::stockField(QString(), all, nullptr).isNull());

  // A made default: as kept now, and a cutting group's word from before.
  const QJsonObject data = cuttingData();
  CHECK(mitcad::cam::madeStockValue(QStringLiteral("steel_1040"), all, data) == QStringLiteral("mitcad/steel_1040"));
  CHECK(mitcad::cam::madeStockValue(QStringLiteral("aluminium_6061"), all, data) == QStringLiteral("mitcad/aluminum"));
  CHECK(mitcad::cam::madeStockValue(QStringLiteral("user/shop-brass"), all, data) == QStringLiteral("user/shop-brass"));
  CHECK(mitcad::cam::madeStockValue(QStringLiteral("design/other"), all, data).isEmpty());
  CHECK(mitcad::cam::madeStockValue(QStringLiteral("brass_c360"), all, data).isEmpty());
  CHECK(mitcad::cam::madeStockValue(QString(), all, data).isEmpty());
}

void lines() {
  // A body's steel, cut as another name.
  QJsonObject now{{QStringLiteral("from"), QStringLiteral("body")},   {QStringLiteral("id"), QStringLiteral("steel")},
                  {QStringLiteral("name"), QStringLiteral("Steel")},  {QStringLiteral("source"), QStringLiteral("body")},
                  {QStringLiteral("owner"), QStringLiteral("Body1")}, {QStringLiteral("group"), QStringLiteral("steel_1040")}};
  CHECK(mitcad::cam::stockLine(now) == QStringLiteral("Steel from Body1, cut as Steel 1040"));
  CHECK(mitcad::cam::fromBodyText(now) == QStringLiteral("From Body (Steel)"));
  now.insert(QStringLiteral("source"), QStringLiteral("component"));
  now.insert(QStringLiteral("owner"), QStringLiteral("Bracket"));
  now.insert(QStringLiteral("own_numbers"), true);
  CHECK(mitcad::cam::stockLine(now) ==
        QStringLiteral("Steel from the component Bracket, cut as Steel 1040, with cutting values of its own"));
  now.insert(QStringLiteral("source"), QStringLiteral("design"));
  CHECK(mitcad::cam::stockLine(now).startsWith(QStringLiteral("Steel, the material of the design")));
  // Picked by hand, its group of the same name; the body's beside From Body.
  const QJsonObject picked{
      {QStringLiteral("from"), QStringLiteral("picked")},
      {QStringLiteral("id"), QStringLiteral("steel_4140")},
      {QStringLiteral("name"), QStringLiteral("Alloy Steel 4140")},
      {QStringLiteral("group"), QStringLiteral("steel_4140")},
      {QStringLiteral("body_material"), QJsonObject{{QStringLiteral("id"), QStringLiteral("aluminum")},
                                                    {QStringLiteral("name"), QStringLiteral("Aluminum")}}}};
  CHECK(mitcad::cam::stockLine(picked) == QStringLiteral("Alloy Steel 4140, picked by hand"));
  CHECK(mitcad::cam::fromBodyText(picked) == QStringLiteral("From Body (Aluminum)"));
  // No material: nothing under it but the setup's warning.
  const QJsonObject none{{QStringLiteral("from"), QStringLiteral("body")},
                         {QStringLiteral("missing"), QStringLiteral("no_material")}};
  CHECK(mitcad::cam::stockLine(none).isEmpty());
  CHECK(mitcad::cam::fromBodyText(none) == QStringLiteral("From Body"));

  CHECK(mitcad::cam::cuttingGroups().size() == 15);
  CHECK(mitcad::cam::cuttingGroupName(QStringLiteral("titanium_6al4v")) == QStringLiteral("Titanium 6Al-4V"));
  CHECK(mitcad::cam::cuttingGroupName(QStringLiteral("other")) == QStringLiteral("other"));
}

} // namespace

int camStockMaterialsTests() {
  failures = 0;
  offered();
  values();
  lines();
  return failures;
}

MITCAD_UNIT_TEST(camStockMaterialsTests);
