// SPDX-License-Identifier: MIT
#include "PurchasedItems.hpp"

#include <QObject>

namespace mitcad::build {
namespace {

QString text(const QJsonObject& object, const char* key) { return object.value(QLatin1String(key)).toString(); }

// An expression as the query gives it: a text, or a number (an item saved
// with its values).
QString expressionText(const QJsonValue& value) {
  if (value.isDouble()) {
    return QString::number(value.toDouble(), 'g', 15);
  }
  return value.toString();
}

} // namespace

PurchasedItemFields purchasedItemFields(const QJsonObject& item) {
  PurchasedItemFields fields;
  fields.designation = text(item, "designation");
  fields.quantity = expressionText(item.value(QStringLiteral("quantity")));
  fields.length = expressionText(item.value(QStringLiteral("length")));
  fields.supplier = text(item, "supplier");
  fields.partNumber = text(item, "part_number");
  fields.productPage = text(item, "supplier_url");
  return fields;
}

QJsonObject purchasedItemNamed(const QJsonArray& items, const QString& designation) {
  for (const QJsonValue& value : items) {
    const QJsonObject item = value.toObject();
    if (text(item, "designation") == designation) {
      return item;
    }
  }
  return {};
}

QJsonObject addPurchasedItemCommand(const PurchasedItemFields& fields) {
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("add_purchased_item")},
                      {QStringLiteral("designation"), fields.designation.trimmed()},
                      {QStringLiteral("quantity"), fields.quantity.trimmed()},
                      {QStringLiteral("supplier"), fields.supplier.trimmed()},
                      {QStringLiteral("part_number"), fields.partNumber.trimmed()},
                      {QStringLiteral("supplier_url"), fields.productPage.trimmed()}};
  if (!fields.length.trimmed().isEmpty()) {
    command.insert(QStringLiteral("length"), fields.length.trimmed());
  }
  return command;
}

QJsonObject editPurchasedItemCommand(const PurchasedItemFields& before, const PurchasedItemFields& after) {
  QJsonObject command;
  const auto changed = [&command](const char* key, const QString& was, const QString& now) {
    if (now.trimmed() != was.trimmed()) {
      command.insert(QLatin1String(key), now.trimmed());
    }
  };
  changed("new_designation", before.designation, after.designation);
  changed("quantity", before.quantity, after.quantity);
  changed("length", before.length, after.length);
  changed("supplier", before.supplier, after.supplier);
  changed("part_number", before.partNumber, after.partNumber);
  changed("supplier_url", before.productPage, after.productPage);
  if (command.isEmpty()) {
    return command;
  }
  command.insert(QStringLiteral("cmd"), QStringLiteral("edit_purchased_item"));
  command.insert(QStringLiteral("designation"), before.designation);
  return command;
}

bool ownPurchasedRow(const QJsonObject& row, const QJsonValue& root, const QStringList& own,
                     const QString& currentDesign) {
  const QString item = text(row, "purchased_item");
  if (item.isEmpty() || !row.value(QStringLiteral("purchased")).toBool() || root.isUndefined() ||
      row.value(QStringLiteral("component")) != root || !own.contains(item)) {
    return false;
  }
  const QString design = text(row, "design_path");
  return design.isEmpty() || design == currentDesign;
}

QString purchasedCellField(const QJsonObject& row, const QString& heading) {
  if (heading == QObject::tr("Quantity")) {
    return QStringLiteral("quantity");
  }
  if (heading == QObject::tr("Supplier")) {
    return QStringLiteral("supplier");
  }
  if (heading == QObject::tr("Part Number")) {
    return QStringLiteral("part_number");
  }
  // The Component cell shows an item cut to a length with its length after
  // the designation ("Hinge pin, 98 mm"): renamed in Edit Purchased Item…
  // only.
  if (heading == QObject::tr("Component") && !row.contains(QStringLiteral("length"))) {
    return QStringLiteral("new_designation");
  }
  return QString();
}

QJsonObject purchasedCellCommand(const QJsonObject& row, const QString& field, const QString& text) {
  return {{QStringLiteral("cmd"), QStringLiteral("edit_purchased_item")},
          {QStringLiteral("designation"), row.value(QStringLiteral("purchased_item")).toString()},
          {field, text.trimmed()}};
}

} // namespace mitcad::build
