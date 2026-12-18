// SPDX-License-Identifier: MIT
#pragma once

// A design's purchased items in the application (mitcad#5005, app/COMMANDS.md
// "Purchased items in the application"): the rows of things bought that the
// design does not model (grease, paint, fluids, magnets, pins), kept by the
// model (`add_purchased_item`, `edit_purchased_item`,
// `remove_purchased_item`, the `purchased_items` query; reference/linked-designs.md
// "Purchased items of a design"). This part is plain Qt Core, read by the
// unit test purchased_items: the fields as the dialog shows them, the
// commands they give, and which cells of a Bill of
// Materials row of one of the design's own items can be typed in. The
// dialog and the commands that open it are PurchasedItemDialog.hpp.

#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QString>
#include <QStringList>

namespace mitcad::build {

// A purchased item's fields, each as written (the quantity and the length
// expressions of the design's parameters; an empty length: none).
struct PurchasedItemFields {
  QString designation;
  QString quantity;
  QString length;
  QString supplier;
  QString partNumber;
  QString productPage; // the model's supplier_url
};

// The fields of an item of the `purchased_items` query (its `quantity` and
// `length` as written; a length null: none).
PurchasedItemFields purchasedItemFields(const QJsonObject& item);

// The item of `designation` among the query's `items`; an empty object when
// the design has none of that designation.
QJsonObject purchasedItemNamed(const QJsonArray& items, const QString& designation);

// The add_purchased_item command of the fields, each trimmed; the length
// left out when it is empty. The model refuses what it cannot take (no
// designation, a quantity with a unit) in words.
QJsonObject addPurchasedItemCommand(const PurchasedItemFields& fields);

// The edit_purchased_item command of the fields that differ from `before`
// (trimmed; an emptied length removes it); an empty object when none does.
QJsonObject editPurchasedItemCommand(const PurchasedItemFields& before, const PurchasedItemFields& after);

// Whether a `parts_list` row is one of the design's own purchased items: a
// purchased item's row (`purchased_item`) of the root (`root`, the
// `purchased_items` query's `component`) whose designation is among `own`,
// and in the Project scope a row of the window's design (`currentDesign`,
// the rows' `design_path`). An item of an inserted design is not.
bool ownPurchasedRow(const QJsonObject& row, const QJsonValue& root, const QStringList& own,
                     const QString& currentDesign);

// What a cell of such a row under the column `heading` sets
// (`new_designation` in Component, `quantity`, `supplier`, `part_number`);
// empty for the other columns, and for Component on an item cut to a length,
// whose cell shows its length after the designation.
QString purchasedCellField(const QJsonObject& row, const QString& heading);

// The edit_purchased_item command that sets the row's item's `field` to
// `text` (trimmed).
QJsonObject purchasedCellCommand(const QJsonObject& row, const QString& field, const QString& text);

} // namespace mitcad::build
