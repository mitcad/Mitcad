// SPDX-License-Identifier: MIT
#include "ProjectBom.hpp"

#include <algorithm>

#include <QHash>
#include <QSet>

namespace mitcad::build {
namespace {

QString text(const QJsonObject& object, const char* key) { return object.value(QLatin1String(key)).toString(); }

// A row's design: its own path in the Project scope, else the list's.
QString designOf(const QJsonObject& row, const QString& design) {
  const QString own = text(row, "design_path");
  return own.isEmpty() ? design : own;
}

QString numberKey(const QString& number) { return number.trimmed().toLower(); }

QString useKey(const QString& design, const QString& owner) { return design + QLatin1Char('\n') + owner; }

} // namespace

QJsonObject cellTarget(const QJsonObject& row, BomCell cell, const QString& key) {
  if (text(row, "owner").isEmpty() || !text(row, "read_only").isEmpty()) {
    return {};
  }
  const QJsonObject edit = row.value(QStringLiteral("edit")).toObject();
  QJsonValue target;
  switch (cell) {
  case BomCell::PartNumber:
    target = edit.value(QStringLiteral("part_number"));
    break;
  case BomCell::Supplier:
    target = edit.value(QStringLiteral("supplier"));
    break;
  case BomCell::Property:
    target = edit.value(QStringLiteral("properties")).toObject().value(key);
    break;
  }
  const QJsonObject found = target.toObject();
  if (text(found, "set").isEmpty() || text(found, "key").isEmpty()) {
    return {};
  }
  return found;
}

QJsonObject cellCommand(const QJsonObject& row, const QJsonObject& target, const QString& typed) {
  return {{QStringLiteral("cmd"), QStringLiteral("set_property")},
          {QStringLiteral("owner"), text(row, "owner")},
          {QStringLiteral("set"), text(target, "set")},
          {QStringLiteral("key"), text(target, "key")},
          {QStringLiteral("value"), typed.trimmed()}};
}

QVector<NumberUse> numberUses(const QJsonArray& numbers, const QVector<QJsonObject>& rows, const QString& design) {
  QVector<NumberUse> uses;
  QHash<QString, int> at;
  // The rows first: the designs as they are now.
  for (const QJsonObject& row : rows) {
    const QString owner = text(row, "owner");
    if (owner.isEmpty()) {
      continue;
    }
    const QString path = designOf(row, design);
    const QString key = useKey(path, owner);
    if (at.contains(key)) {
      continue;
    }
    at.insert(key, static_cast<int>(uses.size()));
    uses.append({path, owner, text(row, "part_number").trimmed(), text(row, "designation")});
  }
  for (const QJsonValue& value : numbers) {
    const QJsonObject saved = value.toObject();
    const QString key = useKey(text(saved, "design"), text(saved, "owner"));
    if (at.contains(key)) {
      continue;
    }
    at.insert(key, static_cast<int>(uses.size()));
    uses.append({text(saved, "design"), text(saved, "owner"), text(saved, "number").trimmed(), QString()});
  }
  return uses;
}

const NumberUse* otherUse(const QVector<NumberUse>& uses, const QString& number, const QString& design,
                          const QString& owner) {
  const QString wanted = numberKey(number);
  if (wanted.isEmpty()) {
    return nullptr;
  }
  for (const NumberUse& use : uses) {
    if (numberKey(use.number) == wanted && !(use.design == design && use.owner == owner)) {
      return &use;
    }
  }
  return nullptr;
}

QStringList sharedNumbers(const QVector<NumberUse>& uses) {
  QHash<QString, int> count;
  for (const NumberUse& use : uses) {
    if (!numberKey(use.number).isEmpty()) {
      ++count[numberKey(use.number)];
    }
  }
  QStringList shared;
  QSet<QString> listed;
  for (const NumberUse& use : uses) {
    const QString key = numberKey(use.number);
    if (count.value(key) > 1 && !listed.contains(key)) {
      listed.insert(key);
      shared << use.number;
    }
  }
  return shared;
}

QVector<MissingNumber> missingNumbers(const QVector<QJsonObject>& rows, const QString& design) {
  QVector<MissingNumber> missing;
  QSet<QString> seen;
  QSet<QString> numbered;
  // An owner with a number in any of its rows has one.
  for (const QJsonObject& row : rows) {
    if (!text(row, "part_number").trimmed().isEmpty()) {
      numbered.insert(useKey(designOf(row, design), text(row, "owner")));
    }
  }
  for (const QJsonObject& row : rows) {
    if (!text(row, "part_number").trimmed().isEmpty() ||
        text(row, "bom_structure") == QStringLiteral("Reference") ||
        row.value(QStringLiteral("purchased")).toBool()) {
      continue;
    }
    const QJsonObject target = cellTarget(row, BomCell::PartNumber);
    if (target.isEmpty()) {
      continue;
    }
    const QString path = designOf(row, design);
    const QString key = useKey(path, text(row, "owner"));
    if (seen.contains(key) || numbered.contains(key)) {
      continue;
    }
    seen.insert(key);
    const QString name = text(row, "designation").isEmpty() ? text(row, "name") : text(row, "designation");
    missing.append({path, text(row, "owner"), name, target});
  }
  return missing;
}

QVector<QPair<QString, QJsonArray>> assignCommands(const QVector<MissingNumber>& missing, const QStringList& numbers) {
  QVector<QPair<QString, QJsonArray>> byDesign;
  for (int i = 0; i < missing.size() && i < numbers.size(); ++i) {
    const MissingNumber& item = missing[i];
    const QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("set_property")},
                              {QStringLiteral("owner"), item.owner},
                              {QStringLiteral("set"), text(item.target, "set")},
                              {QStringLiteral("key"), text(item.target, "key")},
                              {QStringLiteral("value"), numbers[i]}};
    auto found = std::find_if(byDesign.begin(), byDesign.end(),
                              [&item](const QPair<QString, QJsonArray>& entry) { return entry.first == item.design; });
    if (found == byDesign.end()) {
      QJsonArray commands;
      commands.append(command);
      byDesign.append({item.design, commands});
    } else {
      found->second.append(command);
    }
  }
  return byDesign;
}

} // namespace mitcad::build
