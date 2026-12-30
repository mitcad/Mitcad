// SPDX-License-Identifier: MIT
#include "OrderList.hpp"

#include <algorithm>
#include <iterator>

#include <QJsonValue>
#include <QObject>

namespace mitcad::build {
namespace {

QString text(const QJsonObject& object, const char* key) { return object.value(QLatin1String(key)).toString(); }

// The parts a row counts, one a line: "M6x20 × 4", its design first in the
// Project scope.
QStringList partLines(const QJsonArray& parts) {
  QStringList lines;
  for (const QJsonValue& value : parts) {
    const QJsonObject part = value.toObject();
    const QString design = text(part, "design");
    const QString name = design.isEmpty() ? text(part, "name") : design + QLatin1Char('/') + text(part, "name");
    lines << QStringLiteral("%1 × %2").arg(name, QString::number(part.value(QStringLiteral("pieces")).toInt()));
  }
  return lines;
}

// The articles of a choice as they are chosen from.
QVector<OrderArticleChoice> articlesOf(const QJsonObject& choice) {
  QVector<OrderArticleChoice> articles;
  for (const QJsonValue& value : choice.value(QStringLiteral("articles")).toArray()) {
    const QJsonObject article = value.toObject();
    const QString number = text(article, "shop_part_number");
    const QString material = text(article, "material");
    articles.append(OrderArticleChoice{
        text(article, "part_number"),
        material.isEmpty() ? number : QStringLiteral("%1 (%2)").arg(number, material)});
  }
  return articles;
}

QString whyLeftOut(const QString& reason, const QString& supplier) {
  if (reason == QStringLiteral("no_part_number")) {
    return QObject::tr("No part number");
  }
  if (reason == QStringLiteral("cut_to_length")) {
    return QObject::tr("Cut to length, not counted in pieces");
  }
  return supplier.isEmpty() ? QObject::tr("No supplier") : QObject::tr("Not sold by %1").arg(supplier);
}

QString quoted(const QString& cell) {
  return QStringLiteral("\"%1\"").arg(QString(cell).replace(QLatin1Char('"'), QStringLiteral("\"\"")));
}

} // namespace

OrderListData orderListData(const QJsonObject& answer) {
  OrderListData list;
  const QJsonObject supplier = answer.value(QStringLiteral("supplier")).toObject();
  list.supplier = text(supplier, "id");
  list.supplierName = text(supplier, "name");
  list.numbersArePacks = supplier.value(QStringLiteral("numbers_are_packs")).toBool();
  for (const QJsonValue& value : answer.value(QStringLiteral("suppliers")).toArray()) {
    const QJsonObject one = value.toObject();
    list.suppliers.append(OrderSupplierChoice{text(one, "id"), text(one, "name")});
  }
  for (const QJsonValue& value : answer.value(QStringLiteral("unresolved")).toArray()) {
    const QJsonObject part = value.toObject();
    const QJsonObject choice = part.value(QStringLiteral("choice")).toObject();
    OrderRow row;
    row.designation = text(part, "designation");
    row.pieces = part.value(QStringLiteral("pieces")).toInt();
    row.parts = partLines(QJsonArray{part});
    row.unresolved = true;
    row.choices.append(choice);
    row.articles = articlesOf(choice);
    list.rows.append(row);
  }
  list.unresolved = static_cast<int>(list.rows.size());
  for (const QJsonValue& value : answer.value(QStringLiteral("lines")).toArray()) {
    const QJsonObject line = value.toObject();
    OrderRow row;
    row.partNumber = text(line, "shop_part_number");
    row.designation = text(line, "designation");
    row.material = text(line, "material");
    row.pieces = line.value(QStringLiteral("pieces")).toInt();
    row.packs = line.value(QStringLiteral("packs")).toInt();
    row.pack = line.value(QStringLiteral("pack")).toInt();
    row.needsPacks = line.value(QStringLiteral("unresolved")).toBool();
    list.withoutPacks += row.needsPacks ? 1 : 0;
    row.productUrl = text(line, "product_url");
    row.parts = partLines(line.value(QStringLiteral("parts")).toArray());
    row.choices = line.value(QStringLiteral("choices")).toArray();
    if (!row.choices.isEmpty()) {
      const QJsonObject choice = row.choices.first().toObject();
      row.articles = articlesOf(choice);
      const QJsonArray articles = choice.value(QStringLiteral("articles")).toArray();
      for (int i = 0; i < articles.size(); ++i) {
        if (text(articles.at(i).toObject(), "shop_part_number") == row.partNumber) {
          row.chosen = i;
        }
      }
    }
    list.rows.append(row);
  }
  for (const QJsonValue& value : answer.value(QStringLiteral("left_out")).toArray()) {
    const QJsonObject part = value.toObject();
    OrderLeftOut left;
    left.designation = text(part, "designation");
    left.pieces = part.value(QStringLiteral("pieces")).toInt();
    left.supplier = text(part, "supplier");
    left.partNumber = text(part, "part_number");
    left.why = whyLeftOut(text(part, "reason"), list.supplierName);
    left.parts = partLines(part.value(QStringLiteral("parts")).toArray());
    for (const QJsonValue& entry : part.value(QStringLiteral("codes")).toArray()) {
      const QJsonObject code = entry.toObject();
      left.codes << QStringLiteral("%1 × %2").arg(
          QString::number(code.value(QStringLiteral("pieces")).toInt()), text(code, "code"));
    }
    list.leftOut.append(left);
  }
  for (const QJsonValue& value : answer.value(QStringLiteral("forms")).toArray()) {
    const QJsonObject form = value.toObject();
    list.forms.append(OrderUploadForm{text(form, "id"), text(form, "name"), text(form, "extension")});
  }
  return list;
}

QStringList orderNotes(const OrderListData& list) {
  QStringList notes;
  if (list.unresolved > 0) {
    notes << QObject::tr("%n part(s) left out until an article is chosen.", nullptr, list.unresolved);
  }
  if (list.withoutPacks > 0) {
    notes << QObject::tr("%n article(s) left out until the packs to order are given.", nullptr, list.withoutPacks);
  }
  if (!list.leftOut.isEmpty()) {
    const int count = static_cast<int>(list.leftOut.size());
    notes << (list.supplierName.isEmpty()
                  ? QObject::tr("%n purchased part(s) left out: no supplier is known.", nullptr, count)
                  : QObject::tr("%n purchased part(s) left out: not ordered from %1.", nullptr, count)
                        .arg(list.supplierName));
  }
  // The machining the profiles are ordered with (mitcad#7472).
  for (const OrderLeftOut& left : list.leftOut) {
    if (!left.codes.isEmpty()) {
      notes << QObject::tr("%1: ordered cut to length with %2.").arg(left.designation, left.codes.join(QStringLiteral(", ")));
    }
  }
  return notes;
}

QString orderCsv(const OrderListData& list) {
  const QString end = QStringLiteral("\r\n");
  const QString quantity = list.numbersArePacks ? QObject::tr("Packs") : QObject::tr("Pieces");
  QString csv =
      QStringList{quoted(QObject::tr("Part Number")), quoted(quantity), quoted(QObject::tr("Designation"))}.join(
          QLatin1Char(',')) +
      end;
  for (const OrderRow& row : list.rows) {
    // Never the pieces where the number means a pack (mitcad#6313).
    if (row.unresolved || row.needsPacks) {
      continue;
    }
    const int count = list.numbersArePacks ? row.packs : row.pieces;
    csv += QStringList{quoted(row.partNumber), QString::number(count), quoted(row.designation)}.join(
               QLatin1Char(',')) +
           end;
  }
  const QStringList notes = orderNotes(list);
  for (const QString& note : notes) {
    csv += QStringLiteral(",,") + quoted(note) + end;
  }
  return csv;
}

QVector<QPair<QString, QJsonArray>> orderChoiceCommands(const QJsonArray& choices, const QString& partNumber) {
  QVector<QPair<QString, QJsonArray>> designs;
  for (const QJsonValue& value : choices) {
    const QJsonObject choice = value.toObject();
    QJsonObject command{{QStringLiteral("owner"), text(choice, "owner")},
                        {QStringLiteral("set"), text(choice, "set")},
                        {QStringLiteral("key"), text(choice, "key")}};
    if (partNumber.isEmpty()) {
      command.insert(QStringLiteral("cmd"), QStringLiteral("remove_property"));
    } else {
      // Only an article the part has: a line may count several parts.
      const QVector<OrderArticleChoice> articles = articlesOf(choice);
      const bool has = std::any_of(articles.cbegin(), articles.cend(), [&](const OrderArticleChoice& article) {
        return article.partNumber == partNumber;
      });
      if (!has) {
        continue;
      }
      command.insert(QStringLiteral("cmd"), QStringLiteral("set_property"));
      command.insert(QStringLiteral("value"), partNumber);
      command.insert(QStringLiteral("type"), QStringLiteral("text"));
    }
    const QString design = text(choice, "design_path");
    auto at = std::find_if(designs.begin(), designs.end(), [&](const auto& one) { return one.first == design; });
    if (at == designs.end()) {
      designs.append(qMakePair(design, QJsonArray()));
      at = std::prev(designs.end());
    }
    at->second.append(command);
  }
  return designs;
}

} // namespace mitcad::build
