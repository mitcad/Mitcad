// SPDX-License-Identifier: MIT
#include "ProjectBom.hpp"

#include <algorithm>
#include <utility>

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

// Every library part of the design equal to the row's, its own among them
// (mitcad#7323); empty without equals.
QJsonArray equalParts(const QJsonObject& row) { return row.value(QStringLiteral("equal_parts")).toArray(); }

// Whose use it is: equal library parts of a design are one part.
QString partKey(const NumberUse& use) { return useKey(use.design, use.equal.isEmpty() ? use.owner : use.equal); }

// The part number most of the equal parts have, the first of as many;
// empty when none has one.
QString equalNumber(const QJsonArray& equal) {
  QStringList numbers;
  QHash<QString, int> count;
  for (const QJsonValue& value : equal) {
    const QString number = text(value.toObject(), "part_number").trimmed();
    if (!number.isEmpty()) {
      numbers << number;
      ++count[numberKey(number)];
    }
  }
  QString most;
  for (const QString& number : std::as_const(numbers)) {
    if (most.isEmpty() || count.value(numberKey(number)) > count.value(numberKey(most))) {
      most = number;
    }
  }
  return most;
}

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
  const auto add = [&uses, &at](const NumberUse& use) {
    const QString key = useKey(use.design, use.owner);
    if (!use.owner.isEmpty() && !at.contains(key)) {
      at.insert(key, static_cast<int>(uses.size()));
      uses.append(use);
    }
  };
  // The rows first: the designs as they are now.
  for (const QJsonObject& row : rows) {
    const QString path = designOf(row, design);
    const QString name = text(row, "designation");
    const QJsonArray equal = equalParts(row);
    if (equal.isEmpty()) {
      add({path, text(row, "owner"), text(row, "part_number").trimmed(), name, QString()});
      continue;
    }
    const QString first = text(equal.first().toObject(), "owner");
    for (const QJsonValue& value : equal) {
      const QJsonObject part = value.toObject();
      add({path, text(part, "owner"), text(part, "part_number").trimmed(), name, first});
    }
  }
  for (const QJsonValue& value : numbers) {
    const QJsonObject saved = value.toObject();
    add({text(saved, "design"), text(saved, "owner"), text(saved, "number").trimmed(), QString(), QString()});
  }
  return uses;
}

const NumberUse* otherUse(const QVector<NumberUse>& uses, const QString& number, const QString& design,
                          const QString& owner) {
  const QString wanted = numberKey(number);
  if (wanted.isEmpty()) {
    return nullptr;
  }
  // The part `owner` is of, with its equals.
  const auto own = std::find_if(uses.cbegin(), uses.cend(), [&design, &owner](const NumberUse& use) {
    return use.design == design && use.owner == owner;
  });
  const QString part = own == uses.cend() ? useKey(design, owner) : partKey(*own);
  for (const NumberUse& use : uses) {
    if (numberKey(use.number) == wanted && partKey(use) != part) {
      return &use;
    }
  }
  return nullptr;
}

QStringList sharedNumbers(const QVector<NumberUse>& uses) {
  // The parts of each number.
  QHash<QString, QSet<QString>> parts;
  for (const NumberUse& use : uses) {
    if (!numberKey(use.number).isEmpty()) {
      parts[numberKey(use.number)].insert(partKey(use));
    }
  }
  QStringList shared;
  QSet<QString> listed;
  for (const NumberUse& use : uses) {
    const QString key = numberKey(use.number);
    if (parts.value(key).size() > 1 && !listed.contains(key)) {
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
    if (text(row, "bom_structure") == QStringLiteral("Reference") ||
        row.value(QStringLiteral("purchased")).toBool()) {
      continue;
    }
    const QString name = text(row, "designation").isEmpty() ? text(row, "name") : text(row, "designation");
    // Equal library parts: one number for them all, also for those the view
    // lists in another row or not at all.
    if (const QJsonArray equal = equalParts(row); !equal.isEmpty()) {
      const QString path = designOf(row, design);
      const QString key = useKey(path, text(equal.first().toObject(), "owner"));
      if (!text(row, "read_only").isEmpty() || seen.contains(key)) {
        continue;
      }
      seen.insert(key);
      MissingNumber part{path, {}, name, equalNumber(equal)};
      for (const QJsonValue& value : equal) {
        const QJsonObject one = value.toObject();
        const QJsonObject target = one.value(QStringLiteral("edit")).toObject();
        if (text(one, "part_number").trimmed().isEmpty() && !target.isEmpty()) {
          part.owners.append(UnnumberedOwner{text(one, "owner"), target});
        }
      }
      if (!part.owners.isEmpty()) {
        missing.append(part);
      }
      continue;
    }
    if (!text(row, "part_number").trimmed().isEmpty()) {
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
    missing.append(MissingNumber{path, {UnnumberedOwner{text(row, "owner"), target}}, name, QString()});
  }
  return missing;
}

int newNumberCount(const QVector<MissingNumber>& missing) {
  return static_cast<int>(
      std::count_if(missing.cbegin(), missing.cend(), [](const MissingNumber& part) { return part.number.isEmpty(); }));
}

QVector<QPair<QString, QJsonArray>> assignCommands(const QVector<MissingNumber>& missing, const QStringList& numbers) {
  QVector<QPair<QString, QJsonArray>> byDesign;
  qsizetype next = 0;
  for (const MissingNumber& item : missing) {
    QString number = item.number;
    if (number.isEmpty()) {
      if (next >= numbers.size()) {
        continue;
      }
      number = numbers[next++];
    }
    auto found = std::find_if(byDesign.begin(), byDesign.end(),
                              [&item](const QPair<QString, QJsonArray>& entry) { return entry.first == item.design; });
    if (found == byDesign.end()) {
      byDesign.append(QPair<QString, QJsonArray>(item.design, QJsonArray()));
      found = byDesign.end() - 1;
    }
    for (const UnnumberedOwner& one : item.owners) {
      found->second.append(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("set_property")},
                                       {QStringLiteral("owner"), one.owner},
                                       {QStringLiteral("set"), text(one.target, "set")},
                                       {QStringLiteral("key"), text(one.target, "key")},
                                       {QStringLiteral("value"), number}});
    }
  }
  return byDesign;
}

} // namespace mitcad::build
