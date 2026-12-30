// SPDX-License-Identifier: MIT
#include "PropertyTexts.hpp"

#include <cstddef>

#include <QCoreApplication>
#include <QJsonValue>
#include <QRegularExpression>
#include <QStringList>

#include "DocumentSnapshot.hpp"

namespace mitcad {
namespace {

QString field(const QJsonObject& object, const char* name) { return object.value(QLatin1String(name)).toString(); }

// The base types whose values carry a unit (a number may carry an own
// type's label, "kg/m^3").
bool takesUnit(const QString& base) {
  static const QStringList bases{QStringLiteral("number"), QStringLiteral("length"), QStringLiteral("area"),
                                 QStringLiteral("volume"), QStringLiteral("mass"),   QStringLiteral("angle")};
  return bases.contains(base);
}

// The standard types in words, by the model's names (BaseType::as_str).
struct Named {
  const char* id;
  const char* label;
};

constexpr Named kTypes[] = {
    {"text", QT_TRANSLATE_NOOP("mitcad::PropertySetsDialog", "Text")},
    {"integer", QT_TRANSLATE_NOOP("mitcad::PropertySetsDialog", "Integer")},
    {"number", QT_TRANSLATE_NOOP("mitcad::PropertySetsDialog", "Number")},
    {"length", QT_TRANSLATE_NOOP("mitcad::PropertySetsDialog", "Length")},
    {"area", QT_TRANSLATE_NOOP("mitcad::PropertySetsDialog", "Area")},
    {"volume", QT_TRANSLATE_NOOP("mitcad::PropertySetsDialog", "Volume")},
    {"mass", QT_TRANSLATE_NOOP("mitcad::PropertySetsDialog", "Mass")},
    {"angle", QT_TRANSLATE_NOOP("mitcad::PropertySetsDialog", "Angle")},
    {"boolean", QT_TRANSLATE_NOOP("mitcad::PropertySetsDialog", "Yes/No")},
    {"date", QT_TRANSLATE_NOOP("mitcad::PropertySetsDialog", "Date")},
};

// The sources in words, by the model's names (Source::as_str): an imported
// value by the kind of file it came from.
constexpr Named kSources[] = {
    {"user", QT_TRANSLATE_NOOP("mitcad::PropertySetsDialog", "Entered")},
    {"computed", QT_TRANSLATE_NOOP("mitcad::PropertySetsDialog", "Computed")},
    {"library", QT_TRANSLATE_NOOP("mitcad::PropertySetsDialog", "Library")},
    {"rvt", QT_TRANSLATE_NOOP("mitcad::PropertySetsDialog", "Imported (.rvt)")},
    {"ifc", QT_TRANSLATE_NOOP("mitcad::PropertySetsDialog", "Imported (.ifc)")},
    {"ipt", QT_TRANSLATE_NOOP("mitcad::PropertySetsDialog", "Imported (.ipt)")},
    {"f3d", QT_TRANSLATE_NOOP("mitcad::PropertySetsDialog", "Imported (.f3d)")},
    {"3mf", QT_TRANSLATE_NOOP("mitcad::PropertySetsDialog", "Imported (.3mf)")},
    {"pcb", QT_TRANSLATE_NOOP("mitcad::PropertySetsDialog", "Circuit board")},
    {"linked", QT_TRANSLATE_NOOP("mitcad::PropertySetsDialog", "Linked design")},
};

template <std::size_t N> QString labelOf(const Named (&table)[N], const QString& id) {
  for (const Named& named : table) {
    if (id == QLatin1String(named.id)) {
      return QCoreApplication::translate("mitcad::PropertySetsDialog", named.label);
    }
  }
  return id;
}

// The source and its notes, the source given in `source`'s words.
QString sourceWith(const QJsonObject& property, const QString& source) {
  // A standing row (Part number, Description; mitcad#2138) stores nothing
  // yet: no source.
  if (property.value(QStringLiteral("standing")).toBool()) {
    return QString();
  }
  QStringList notes;
  if (property.value(QStringLiteral("inherited")).toBool()) {
    notes << QCoreApplication::translate("QObject", "inherited");
  }
  if (property.value(QStringLiteral("overrides")).toBool()) {
    notes << QCoreApplication::translate("QObject", "overrides");
  }
  if (property.value(QStringLiteral("edited")).toBool()) {
    notes << QCoreApplication::translate("QObject", "edited");
  }
  return notes.isEmpty() ? source : QStringLiteral("%1, %2").arg(source, notes.join(QStringLiteral(", ")));
}

} // namespace

QString propertyShownUnits(const QString& text, const QString& base) {
  if (!takesUnit(base)) {
    return text;
  }
  // A power of a unit's symbol ("mm^2", "kg/m^3"), not of a number.
  static const QRegularExpression squared(QStringLiteral("(?<=[A-Za-z\\x{00B5}\\x{03BC}])\\^2(?![0-9])"));
  static const QRegularExpression cubed(QStringLiteral("(?<=[A-Za-z\\x{00B5}\\x{03BC}])\\^3(?![0-9])"));
  // Degrees and micrometres after a number ("90 deg", "5 um").
  static const QRegularExpression degrees(QStringLiteral("(?<=[0-9]) ?deg\\b"));
  static const QRegularExpression micrometres(QStringLiteral("(?<=[0-9] )um\\b"));
  QString shown = text;
  shown.replace(squared, QStringLiteral("²"));
  shown.replace(cubed, QStringLiteral("³"));
  shown.replace(degrees, QStringLiteral("°"));
  shown.replace(micrometres, QStringLiteral("µm"));
  return shown;
}

QString propertyTypedUnits(const QString& typed, const QString& base) {
  if (!takesUnit(base)) {
    return typed;
  }
  QString model = typed;
  model.replace(QStringLiteral("²"), QStringLiteral("^2"));
  model.replace(QStringLiteral("³"), QStringLiteral("^3"));
  return model;
}

QString propertyShownValue(const QJsonObject& property) {
  return propertyShownUnits(field(property, "text"), field(property, "base"));
}

QString propertyTypeLabel(const QString& type) { return labelOf(kTypes, type); }

QString propertySourceLabel(const QString& source) { return labelOf(kSources, source); }

QString propertySourceText(const QJsonObject& property) {
  return sourceWith(property, propertySourceLabel(field(property, "source")));
}

QString propertySourceLog(const QJsonObject& property) { return sourceWith(property, field(property, "source")); }

QString propertyLevelTitle(const QJsonObject& level) {
  const QString kind = field(level, "level");
  const QString name = field(level, "name");
  // A body by its name alone, not "Body Body1" (mitcad#655).
  if (kind == QLatin1String("body")) {
    return name;
  }
  if (kind == QLatin1String("occurrence")) {
    return QCoreApplication::translate("mitcad::PropertySetsDialog", "Occurrence %1").arg(name);
  }
  // The design's root as the Browser names it (mitcad#5575).
  if (field(level, "owner") == QLatin1String("C0")) {
    return shownComponentName(QStringLiteral("C0"), name);
  }
  return QCoreApplication::translate("mitcad::PropertySetsDialog", "Component %1").arg(name);
}

namespace {

// A level's name alone, as the Browser names it.
QString levelName(const QJsonObject& level) {
  const QString owner = field(level, "owner");
  return owner == QLatin1String("C0") ? shownComponentName(owner, field(level, "name")) : field(level, "name");
}

} // namespace

QString propertySetsTitle(const QJsonArray& levels) {
  const QJsonObject first = levels.at(0).toObject();
  QString name = levelName(first);
  if (name.isEmpty()) {
    return QCoreApplication::translate("mitcad::PropertySetsDialog", "Property Sets");
  }
  const QString in = levelName(levels.at(1).toObject());
  if (field(first, "level") == QLatin1String("body") && !in.isEmpty()) {
    name = QCoreApplication::translate("mitcad::PropertySetsDialog", "%1 in %2").arg(name, in);
  }
  return QCoreApplication::translate("mitcad::PropertySetsDialog", "Property Sets of %1").arg(name);
}

const QStringList& propertyStandardTypes() {
  static const QStringList types = [] {
    QStringList ids;
    for (const Named& named : kTypes) {
      ids << QLatin1String(named.id);
    }
    return ids;
  }();
  return types;
}

QList<PropertyChoice> propertyLevelChoices(const QJsonArray& levels) {
  QList<PropertyChoice> choices;
  for (const QJsonValue& value : levels) {
    const QJsonObject level = value.toObject();
    choices.append(PropertyChoice{propertyLevelTitle(level), field(level, "owner"), QString()});
  }
  return choices;
}

QList<PropertyChoice> propertyTypeChoices(const QList<QPair<QString, QString>>& own) {
  QList<PropertyChoice> choices;
  for (const QString& type : propertyStandardTypes()) {
    choices.append(PropertyChoice{propertyTypeLabel(type), type, type});
  }
  for (const auto& [name, base] : own) {
    choices.append(PropertyChoice{name, name, base});
  }
  return choices;
}

QString propertyShownUnit(const QString& unit, const QString& base) {
  if (!takesUnit(base)) {
    return unit;
  }
  static const QRegularExpression squared(QStringLiteral("(?<=[A-Za-z\\x{00B5}\\x{03BC}])\\^2(?![0-9])"));
  static const QRegularExpression cubed(QStringLiteral("(?<=[A-Za-z\\x{00B5}\\x{03BC}])\\^3(?![0-9])"));
  // Degrees and micrometres as whole unit names ("deg", "mm/deg"), not
  // inside a longer word.
  static const QRegularExpression degrees(QStringLiteral("(?<![A-Za-z])deg(?![A-Za-z])"));
  static const QRegularExpression micrometres(QStringLiteral("(?<![A-Za-z])um(?![A-Za-z])"));
  QString shown = unit;
  shown.replace(squared, QStringLiteral("²"));
  shown.replace(cubed, QStringLiteral("³"));
  shown.replace(degrees, QStringLiteral("°"));
  shown.replace(micrometres, QStringLiteral("µm"));
  return shown;
}

QString propertyTypeRow(const QJsonObject& type) {
  const QString base = field(type, "base");
  QString kind = propertyTypeLabel(base);
  const QString unit = propertyShownUnit(field(type, "unit").trimmed(), base);
  if (!unit.isEmpty()) {
    kind = QStringLiteral("%1, %2").arg(kind, unit);
  }
  QStringList values;
  for (const QJsonValue& value : type.value(QStringLiteral("values")).toArray()) {
    values << propertyShownUnits(field(value.toObject(), "text"), base);
  }
  const QString row = QStringLiteral("%1 (%2)").arg(field(type, "name"), kind);
  return values.isEmpty() ? row : QStringLiteral("%1: %2").arg(row, values.join(QStringLiteral(", ")));
}

} // namespace mitcad
