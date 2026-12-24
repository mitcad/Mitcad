// SPDX-License-Identifier: MIT
#include "LoadCases.hpp"

#include <algorithm>
#include <cmath>
#include <initializer_list>
#include <utility>
#include <vector>

#include <QCoreApplication>
#include <QLocale>
#include <QStringList>

namespace mitcad::simulate {
namespace {

QString said(const char* text) { return QCoreApplication::translate("LoadCases", text); }

// The decimals that give the largest of some values four digits, 0 to 6.
int decimalsFor(double largest) {
  if (!(largest > 0.0) || !std::isfinite(largest)) {
    return 0;
  }
  return std::clamp(3 - static_cast<int>(std::floor(std::log10(largest))), 0, 6);
}

} // namespace

QString everyLoadCase() { return QStringLiteral("all"); }

QString oneLoadCase(const QString& name) { return QStringLiteral("case:") + name; }

bool inLoadCases(const QJsonObject& load) {
  return load.value(QStringLiteral("type")).toString() != QStringLiteral("point_mass");
}

QJsonArray casesWithLoad(const QJsonArray& cases, const QString& load, const QString& chosen) {
  QJsonArray out;
  for (const QJsonValue& value : cases) {
    QJsonObject entry = value.toObject();
    if (chosen == everyLoadCase() || chosen == oneLoadCase(entry.value(QStringLiteral("name")).toString())) {
      QJsonArray loads = entry.value(QStringLiteral("loads")).toArray();
      loads.append(QJsonArray{load, 1.0});
      entry.insert(QStringLiteral("loads"), loads);
    }
    out.append(entry);
  }
  return out;
}

QString factorText(double factor) { return QString::number(factor, 'g', QLocale::FloatingPointShortest); }

QString loadCaseLoads(const QJsonObject& loadCase) {
  QLocale locale;
  locale.setNumberOptions(locale.numberOptions() | QLocale::OmitGroupSeparator);
  QStringList loads;
  for (const QJsonValue& value : loadCase.value(QStringLiteral("loads")).toArray()) {
    const QJsonArray entry = value.toArray();
    const QString name = entry.at(0).toString();
    const double factor = entry.at(1).toDouble(1.0);
    loads << (factor == 1.0 ? name
                            : QStringLiteral("%1 × %2").arg(
                                  name, locale.toString(factor, 'g', QLocale::FloatingPointShortest)));
  }
  return loads.isEmpty() ? said(QT_TRANSLATE_NOOP("LoadCases", "no loads")) : loads.join(QStringLiteral(", "));
}

NoteTable reactionsTable(const QJsonObject& solvedCase, const Units& units) {
  NoteTable table;
  const QJsonValue sum = solvedCase.value(QStringLiteral("reactions_sum"));
  const QJsonValue applied = solvedCase.value(QStringLiteral("applied"));
  if (!sum.isObject() || !applied.isObject()) {
    return table;
  }
  std::vector<std::pair<QString, QJsonObject>> rows;
  for (const QJsonValue& value : solvedCase.value(QStringLiteral("reactions")).toArray()) {
    const QJsonObject reaction = value.toObject();
    rows.emplace_back(reaction.value(QStringLiteral("support")).toString(), reaction);
  }
  rows.emplace_back(said(QT_TRANSLATE_NOOP("LoadCases", "Sum of the reactions")), sum.toObject());
  rows.emplace_back(said(QT_TRANSLATE_NOOP("LoadCases", "Sum of the loads")), applied.toObject());

  struct Quantity {
    QString key;
    const QuantityUnit* unit;
    QString heading;
    int decimals;
  };
  std::vector<Quantity> quantities = {
      {QStringLiteral("force"), &units.force, said(QT_TRANSLATE_NOOP("LoadCases", "Force %1 (%2)")), 0},
      {QStringLiteral("moment"), &units.moment, said(QT_TRANSLATE_NOOP("LoadCases", "Moment %1 (%2)")), 0}};
  for (Quantity& quantity : quantities) {
    double largest = 0.0;
    for (const auto& [name, values] : rows) {
      for (const QJsonValue& value : values.value(quantity.key).toArray()) {
        largest = std::max(largest, std::abs(toShown(value.toDouble(), *quantity.unit)));
      }
    }
    quantity.decimals = decimalsFor(largest);
    for (const char* axis : {"X", "Y", "Z"}) {
      table.columns << quantity.heading.arg(QString::fromLatin1(axis), quantity.unit->name);
    }
  }
  for (const auto& [name, values] : rows) {
    NoteTable::Line line;
    line.name = name;
    for (const Quantity& quantity : quantities) {
      const QJsonArray vector = values.value(quantity.key).toArray();
      for (int axis = 0; axis < 3; ++axis) {
        line.cells << localNumber(toShown(vector.at(axis).toDouble(), *quantity.unit), quantity.decimals);
      }
    }
    table.lines.push_back(std::move(line));
  }
  return table;
}

} // namespace mitcad::simulate
