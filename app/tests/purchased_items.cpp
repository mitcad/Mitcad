// SPDX-License-Identifier: MIT
// A design's purchased items in the application (mitcad#5005): an item of
// the `purchased_items` query as the dialog's fields (a number saved with
// its values as a text), the item of a designation, the add command (the
// length left out when empty, the fields trimmed), the edit command of the
// fields that changed only (none: no command; an emptied length removes
// it), which Bill of Materials rows are the design's own items (not an
// inserted design's, not another design's in the Project scope, not a
// bearing's balls) and which of their cells can be typed in.
#include "UnitTests.hpp"
#include "build/PurchasedItems.hpp"

#include <cstdio>

#include <QJsonArray>
#include <QJsonObject>
#include <QObject>
#include <QStringList>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "purchased_items.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad::build;

QJsonObject grease() {
  return {{QStringLiteral("designation"), QStringLiteral("Grease EP2, 400 g cartridge")},
          {QStringLiteral("quantity"), QStringLiteral("1")},
          {QStringLiteral("length"), QJsonValue()},
          {QStringLiteral("supplier"), QString()},
          {QStringLiteral("part_number"), QStringLiteral("GR-400")},
          {QStringLiteral("supplier_url"), QString()},
          {QStringLiteral("value"), QJsonObject{{QStringLiteral("quantity"), 1}, {QStringLiteral("length"), QJsonValue()}}},
          {QStringLiteral("error"), QJsonValue()}};
}

void fieldTests() {
  const PurchasedItemFields fields = purchasedItemFields(grease());
  CHECK(fields.designation == QStringLiteral("Grease EP2, 400 g cartridge"));
  CHECK(fields.quantity == QStringLiteral("1"));
  CHECK(fields.length.isEmpty());
  CHECK(fields.partNumber == QStringLiteral("GR-400"));
  // An item saved with its values: numbers as texts.
  const PurchasedItemFields saved = purchasedItemFields(
      {{QStringLiteral("designation"), QStringLiteral("Hinge pin")}, {QStringLiteral("quantity"), 3},
       {QStringLiteral("length"), 98.5}});
  CHECK(saved.quantity == QStringLiteral("3"));
  CHECK(saved.length == QStringLiteral("98.5"));
  // The item of a designation.
  const QJsonArray items{grease(), QJsonObject{{QStringLiteral("designation"), QStringLiteral("Paint")}}};
  CHECK(purchasedItemNamed(items, QStringLiteral("Paint")).value(QStringLiteral("designation")).toString() ==
        QStringLiteral("Paint"));
  CHECK(purchasedItemNamed(items, QStringLiteral("Oil")).isEmpty());
}

void commandTests() {
  PurchasedItemFields fields;
  fields.designation = QStringLiteral("  Grease EP2, 400 g cartridge ");
  fields.quantity = QStringLiteral("1");
  fields.partNumber = QStringLiteral("GR-400 ");
  QJsonObject add = addPurchasedItemCommand(fields);
  CHECK(add.value(QStringLiteral("cmd")).toString() == QStringLiteral("add_purchased_item"));
  CHECK(add.value(QStringLiteral("designation")).toString() == QStringLiteral("Grease EP2, 400 g cartridge"));
  CHECK(add.value(QStringLiteral("quantity")).toString() == QStringLiteral("1"));
  CHECK(add.value(QStringLiteral("part_number")).toString() == QStringLiteral("GR-400"));
  CHECK(!add.contains(QStringLiteral("length")));
  fields.length = QStringLiteral("Width - 2 mm");
  add = addPurchasedItemCommand(fields);
  CHECK(add.value(QStringLiteral("length")).toString() == QStringLiteral("Width - 2 mm"));
  // An empty designation goes to the model, which refuses it in words.
  fields.designation.clear();
  CHECK(addPurchasedItemCommand(fields).value(QStringLiteral("designation")).toString().isEmpty());

  // Edit: only what changed, by the item's designation as it was.
  const PurchasedItemFields before = purchasedItemFields(grease());
  CHECK(editPurchasedItemCommand(before, before).isEmpty());
  PurchasedItemFields after = before;
  after.quantity = QStringLiteral(" 3 ");
  QJsonObject edit = editPurchasedItemCommand(before, after);
  CHECK(edit.value(QStringLiteral("cmd")).toString() == QStringLiteral("edit_purchased_item"));
  CHECK(edit.value(QStringLiteral("designation")).toString() == QStringLiteral("Grease EP2, 400 g cartridge"));
  CHECK(edit.value(QStringLiteral("quantity")).toString() == QStringLiteral("3"));
  CHECK(edit.size() == 3);
  after.designation = QStringLiteral("Grease EP2");
  after.supplier = QStringLiteral("Lube Co");
  edit = editPurchasedItemCommand(before, after);
  CHECK(edit.value(QStringLiteral("new_designation")).toString() == QStringLiteral("Grease EP2"));
  CHECK(edit.value(QStringLiteral("supplier")).toString() == QStringLiteral("Lube Co"));
  CHECK(edit.value(QStringLiteral("designation")).toString() == QStringLiteral("Grease EP2, 400 g cartridge"));
  // An emptied length removes it.
  PurchasedItemFields cut = before;
  cut.length = QStringLiteral("98 mm");
  PurchasedItemFields uncut = cut;
  uncut.length.clear();
  edit = editPurchasedItemCommand(cut, uncut);
  CHECK(edit.contains(QStringLiteral("length")) && edit.value(QStringLiteral("length")).toString().isEmpty());
}

QJsonObject purchasedRow(const QString& item, const QJsonValue& component) {
  return {{QStringLiteral("component"), component},
          {QStringLiteral("name"), item},
          {QStringLiteral("designation"), item},
          {QStringLiteral("purchased_item"), item},
          {QStringLiteral("quantity"), 1},
          {QStringLiteral("purchased"), true},
          {QStringLiteral("bom_structure"), QStringLiteral("Purchased")}};
}

void rowTests() {
  const QJsonValue root(QStringLiteral("C0"));
  const QStringList own{QStringLiteral("Grease EP2, 400 g cartridge")};
  const QJsonObject row = purchasedRow(QStringLiteral("Grease EP2, 400 g cartridge"), root);
  CHECK(ownPurchasedRow(row, root, own, QString()));
  // Without the root read: none is the design's own.
  CHECK(!ownPurchasedRow(row, QJsonValue(QJsonValue::Undefined), own, QString()));
  // An inserted design's item of the same designation, on its component.
  CHECK(!ownPurchasedRow(purchasedRow(QStringLiteral("Grease EP2, 400 g cartridge"), QStringLiteral("C3")), root, own,
                         QString()));
  // An item of the root the design no longer has.
  CHECK(!ownPurchasedRow(purchasedRow(QStringLiteral("Paint"), root), root, own, QString()));
  // A bearing's balls: purchased, but no item of the design.
  QJsonObject balls = row;
  balls.remove(QStringLiteral("purchased_item"));
  CHECK(!ownPurchasedRow(balls, root, own, QString()));
  // A component's row.
  QJsonObject component = row;
  component.insert(QStringLiteral("purchased"), false);
  CHECK(!ownPurchasedRow(component, root, own, QString()));
  // The Project scope: the window's design's row, not another design's.
  QJsonObject here = row;
  here.insert(QStringLiteral("design_path"), QStringLiteral("assembly.mitcad"));
  CHECK(ownPurchasedRow(here, root, own, QStringLiteral("assembly.mitcad")));
  CHECK(!ownPurchasedRow(here, root, own, QStringLiteral("parts/bracket.mitcad")));

  // The cells: Component, Quantity, Supplier, Part Number; not the rest.
  CHECK(purchasedCellField(row, QObject::tr("Component")) == QStringLiteral("new_designation"));
  CHECK(purchasedCellField(row, QObject::tr("Quantity")) == QStringLiteral("quantity"));
  CHECK(purchasedCellField(row, QObject::tr("Supplier")) == QStringLiteral("supplier"));
  CHECK(purchasedCellField(row, QObject::tr("Part Number")) == QStringLiteral("part_number"));
  CHECK(purchasedCellField(row, QObject::tr("Library")).isEmpty());
  // An item cut to a length shows it after its designation: not renamed in
  // its cell.
  QJsonObject pin = purchasedRow(QStringLiteral("Hinge pin"), root);
  pin.insert(QStringLiteral("designation"), QStringLiteral("Hinge pin, 98 mm"));
  pin.insert(QStringLiteral("length"), 98.0);
  CHECK(purchasedCellField(pin, QObject::tr("Component")).isEmpty());
  CHECK(purchasedCellField(pin, QObject::tr("Quantity")) == QStringLiteral("quantity"));
  // The command by the item's own designation.
  const QJsonObject command = purchasedCellCommand(pin, QStringLiteral("quantity"), QStringLiteral(" 4 "));
  CHECK(command.value(QStringLiteral("cmd")).toString() == QStringLiteral("edit_purchased_item"));
  CHECK(command.value(QStringLiteral("designation")).toString() == QStringLiteral("Hinge pin"));
  CHECK(command.value(QStringLiteral("quantity")).toString() == QStringLiteral("4"));
}

} // namespace

int purchasedItemsTests() {
  failures = 0;
  fieldTests();
  commandTests();
  rowTests();
  return failures;
}
MITCAD_UNIT_TEST(purchasedItemsTests);
