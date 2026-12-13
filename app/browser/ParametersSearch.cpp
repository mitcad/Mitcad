// SPDX-License-Identifier: MIT
#include "ParametersSearch.hpp"

#include <QJsonObject>
#include <QJsonValue>

#include "../forms/FormData.hpp"

namespace mitcad::parameters_search {
namespace {

// A cell's text as the Tables tab's grid shows it (TablesPage's cellText):
// a number the shortest that gives it back, a text as it is.
QString cellText(const QJsonValue& cell) {
  if (cell.isDouble()) {
    return QString::number(cell.toDouble(), 'g', 15);
  }
  return cell.isString() ? cell.toString() : QString();
}

// What a field shows as its value: a choice's label, a number in its unit
// or a text; a bound field its expression. A check box shows none.
QString shownValue(const forms::Field& field) {
  if (!field.binding.isEmpty()) {
    return field.binding;
  }
  switch (field.control()) {
  case forms::Control::DropDown:
  case forms::Control::Pictures: {
    const int index = field.choiceIndex();
    return index >= 0 && index < field.choices.size() ? field.choices.at(index).shown() : field.text;
  }
  case forms::Control::CheckBox:
    return {};
  default:
    return field.text;
  }
}

void addFields(const QVector<forms::Field>& fields, const QString& section, const QString& query,
               QVector<FormHit>& hits) {
  for (const forms::Field& field : fields) {
    if (!field.visible) {
      continue;
    }
    if (matches(field.shownLabel(), query)) {
      hits.push_back({field.name, section, QStringLiteral("label")});
    } else if (matches(field.help, query)) {
      hits.push_back({field.name, section, QStringLiteral("help")});
    } else if (matches(shownValue(field), query)) {
      hits.push_back({field.name, section, QStringLiteral("value")});
    }
  }
}

void addSections(const QVector<forms::Section>& sections, const QString& query, QVector<FormHit>& hits) {
  for (const forms::Section& section : sections) {
    if (!section.visible) {
      continue;
    }
    if (matches(section.shownLabel(), query) || matches(section.help, query)) {
      hits.push_back({QString(), section.group, QStringLiteral("section")});
    }
    addFields(section.fields, section.group, query, hits);
    addSections(section.sections, query, hits);
  }
}

} // namespace

bool matches(const QString& text, const QString& query) {
  const QString wanted = query.trimmed();
  return !wanted.isEmpty() && text.contains(wanted, Qt::CaseInsensitive);
}

QVector<FormHit> formHits(const forms::Form& form, const QString& query) {
  QVector<FormHit> hits;
  if (query.trimmed().isEmpty()) {
    return hits;
  }
  // The fields of no group first, then the sections, as the form shows them.
  addFields(form.fields, QString(), query, hits);
  addSections(form.sections, query, hits);
  return hits;
}

QVector<TableHit> tableHits(const QJsonArray& tables, const QString& query) {
  QVector<TableHit> hits;
  if (query.trimmed().isEmpty()) {
    return hits;
  }
  for (const QJsonValue& value : tables) {
    const QJsonObject table = value.toObject();
    const QString name = table.value(QStringLiteral("name")).toString();
    if (matches(name, query)) {
      hits.push_back({name, QStringLiteral("name")});
    }
    if (matches(table.value(QStringLiteral("comment")).toString(), query)) {
      hits.push_back({name, QStringLiteral("comment")});
    }
    const QJsonArray columns = table.value(QStringLiteral("columns")).toArray();
    for (int c = 0; c < static_cast<int>(columns.size()); ++c) {
      const QJsonObject column = columns.at(c).toObject();
      // As the column's header shows it (TablesPage's columnLabel).
      const QString label = QStringLiteral("%1 [%2]").arg(column.value(QStringLiteral("name")).toString(),
                                                         column.value(QStringLiteral("unit")).toString());
      if (matches(label, query)) {
        hits.push_back({name, QStringLiteral("column"), -1, c});
      }
    }
    const QJsonArray rows = table.value(QStringLiteral("rows")).toArray();
    for (int r = 0; r < static_cast<int>(rows.size()); ++r) {
      const QJsonArray cells = rows.at(r).toArray();
      for (int c = 0; c < static_cast<int>(cells.size()); ++c) {
        if (matches(cellText(cells.at(c)), query)) {
          hits.push_back({name, QStringLiteral("cell"), r, c});
        }
      }
    }
  }
  return hits;
}

int tabToOpen(const QVector<bool>& matching, int current) {
  if (current >= 0 && current < matching.size() && matching.at(current)) {
    return current;
  }
  for (int i = 0; i < matching.size(); ++i) {
    if (matching.at(i)) {
      return i;
    }
  }
  return -1;
}

} // namespace mitcad::parameters_search
