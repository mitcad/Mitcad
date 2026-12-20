// SPDX-License-Identifier: MIT
// The Property Sets window's dialogs in the window's words (mitcad#5598,
// browser/PropertyTexts.hpp):
// - Add Property's Level list names each level by its title, the root
//   "Root" as the Browser names it, never by its stored kind
//   ("component Root");
// - Add Property's Type list and the Property Types dialog's Base type
//   list name the standard types in words ("Volume", "Yes/No"), an own
//   type by its name, each item keeping the stored type it stands for;
// - the Property Types list shows a type's base in words and its unit
//   and values with ² and ³.
#include "UnitTests.hpp"
#include "browser/PropertyTexts.hpp"

#include <cstdio>

#include <QJsonArray>
#include <QJsonObject>
#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "property_dialog_texts.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

// A level as the `property_sets` query gives it.
QJsonObject level(const QString& kind, const QString& owner, const QString& name) {
  return QJsonObject{
      {QStringLiteral("level"), kind}, {QStringLiteral("owner"), owner}, {QStringLiteral("name"), name}};
}

// An own type as the `property_types` query gives it.
QJsonObject ownType(const QString& name, const QString& base, const QString& unit, const QStringList& values) {
  QJsonArray allowed;
  for (const QString& value : values) {
    allowed.append(QJsonObject{{QStringLiteral("value"), value}, {QStringLiteral("text"), value}});
  }
  QJsonObject type{{QStringLiteral("name"), name}, {QStringLiteral("base"), base}, {QStringLiteral("values"), allowed}};
  if (!unit.isEmpty()) {
    type.insert(QStringLiteral("unit"), unit);
  }
  return type;
}

} // namespace

int propertyDialogTextsTests() {
  using namespace mitcad;

  // Add Property's Level list: the levels' titles, their owners the data.
  const QJsonArray levels{level(QStringLiteral("component"), QStringLiteral("C0"), QStringLiteral("Root")),
                          level(QStringLiteral("component"), QStringLiteral("C3"), QStringLiteral("Wall")),
                          level(QStringLiteral("occurrence"), QStringLiteral("O1"), QStringLiteral("Wall:1")),
                          level(QStringLiteral("body"), QStringLiteral("F2.b0"), QStringLiteral("Panel"))};
  const QList<PropertyChoice> levelItems = propertyLevelChoices(levels);
  CHECK(levelItems.size() == 4);
  if (levelItems.size() == 4) {
    CHECK(levelItems[0].text == QStringLiteral("Root"));
    CHECK(levelItems[0].value == QStringLiteral("C0"));
    CHECK(levelItems[1].text == QStringLiteral("Component Wall"));
    CHECK(levelItems[1].value == QStringLiteral("C3"));
    CHECK(levelItems[2].text == QStringLiteral("Occurrence Wall:1"));
    CHECK(levelItems[2].value == QStringLiteral("O1"));
    CHECK(levelItems[3].text == QStringLiteral("Panel"));
    CHECK(levelItems[3].value == QStringLiteral("F2.b0"));
  }
  // No stored kind at the start of an item ("component Root").
  for (const PropertyChoice& item : levelItems) {
    CHECK(!item.text.startsWith(QStringLiteral("component ")));
    CHECK(!item.text.startsWith(QStringLiteral("occurrence ")));
    CHECK(!item.text.startsWith(QStringLiteral("body ")));
  }

  // The standard types as the model names them.
  const QStringList& standard = propertyStandardTypes();
  CHECK(standard.size() == 10);
  CHECK(standard.value(0) == QStringLiteral("text"));
  CHECK(standard.contains(QStringLiteral("volume")));
  CHECK(standard.contains(QStringLiteral("boolean")));

  // The Base type list: every standard type in words, its stored name the
  // data, never shown.
  const QList<PropertyChoice> bases = propertyTypeChoices();
  CHECK(bases.size() == standard.size());
  for (const PropertyChoice& item : bases) {
    CHECK(standard.contains(item.value));
    CHECK(item.base == item.value);
    CHECK(item.text != item.value);
    CHECK(!item.text.isEmpty() && item.text.at(0).isUpper());
  }
  const auto textOf = [](const QList<PropertyChoice>& items, const QString& value) {
    for (const PropertyChoice& item : items) {
      if (item.value == value) {
        return item.text;
      }
    }
    return QString();
  };
  CHECK(textOf(bases, QStringLiteral("volume")) == QStringLiteral("Volume"));
  CHECK(textOf(bases, QStringLiteral("area")) == QStringLiteral("Area"));
  CHECK(textOf(bases, QStringLiteral("text")) == QStringLiteral("Text"));
  CHECK(textOf(bases, QStringLiteral("boolean")) == QStringLiteral("Yes/No"));

  // Add Property's Type list: the standard types, then the own types by
  // their names with their bases.
  const QList<PropertyChoice> types =
      propertyTypeChoices({{QStringLiteral("FireRating"), QStringLiteral("text")},
                           {QStringLiteral("PanelArea"), QStringLiteral("area")}});
  CHECK(types.size() == standard.size() + 2);
  if (types.size() == standard.size() + 2) {
    CHECK(types[0].text == QStringLiteral("Text"));
    CHECK(types[0].value == QStringLiteral("text"));
    const PropertyChoice& fire = types[standard.size()];
    CHECK(fire.text == QStringLiteral("FireRating"));
    CHECK(fire.value == QStringLiteral("FireRating"));
    CHECK(fire.base == QStringLiteral("text"));
    const PropertyChoice& panel = types[standard.size() + 1];
    CHECK(panel.text == QStringLiteral("PanelArea"));
    CHECK(panel.base == QStringLiteral("area"));
  }

  // An own type's unit with ² and ³, degrees and micrometres by their
  // signs; a text's unit as it is.
  CHECK(propertyShownUnit(QStringLiteral("mm^2"), QStringLiteral("area")) == QStringLiteral("mm²"));
  CHECK(propertyShownUnit(QStringLiteral("m^3"), QStringLiteral("volume")) == QStringLiteral("m³"));
  CHECK(propertyShownUnit(QStringLiteral("kg/m^3"), QStringLiteral("number")) == QStringLiteral("kg/m³"));
  CHECK(propertyShownUnit(QStringLiteral("deg"), QStringLiteral("angle")) == QStringLiteral("°"));
  CHECK(propertyShownUnit(QStringLiteral("um"), QStringLiteral("length")) == QStringLiteral("µm"));
  CHECK(propertyShownUnit(QStringLiteral("mm/deg"), QStringLiteral("number")) == QStringLiteral("mm/°"));
  CHECK(propertyShownUnit(QStringLiteral("drum"), QStringLiteral("number")) == QStringLiteral("drum"));
  CHECK(propertyShownUnit(QStringLiteral("kg"), QStringLiteral("mass")) == QStringLiteral("kg"));
  CHECK(propertyShownUnit(QStringLiteral("m^2"), QStringLiteral("text")) == QStringLiteral("m^2"));
  // Typed back as the model reads it.
  CHECK(propertyTypedUnits(propertyShownUnit(QStringLiteral("mm^2"), QStringLiteral("area")),
                           QStringLiteral("area")) == QStringLiteral("mm^2"));

  // The Property Types list: the base in words, the unit and values with
  // ² and ³, no stored word.
  CHECK(propertyTypeRow(ownType(QStringLiteral("FireRating"), QStringLiteral("text"), QString(),
                                {QStringLiteral("EI30"), QStringLiteral("EI60"), QStringLiteral("EI90")})) ==
        QStringLiteral("FireRating (Text): EI30, EI60, EI90"));
  CHECK(propertyTypeRow(ownType(QStringLiteral("PanelArea"), QStringLiteral("area"), QStringLiteral("m^2"),
                                {QStringLiteral("1 m^2"), QStringLiteral("2.5 m^2")})) ==
        QStringLiteral("PanelArea (Area, m²): 1 m², 2.5 m²"));
  CHECK(propertyTypeRow(ownType(QStringLiteral("Tank"), QStringLiteral("volume"), QStringLiteral("m^3"), {})) ==
        QStringLiteral("Tank (Volume, m³)"));
  CHECK(propertyTypeRow(ownType(QStringLiteral("Accepted"), QStringLiteral("boolean"), QString(), {})) ==
        QStringLiteral("Accepted (Yes/No)"));
  CHECK(propertyTypeRow(ownType(QStringLiteral("Density"), QStringLiteral("number"), QStringLiteral("kg/m^3"), {})) ==
        QStringLiteral("Density (Number, kg/m³)"));

  return failures;
}
MITCAD_UNIT_TEST(propertyDialogTextsTests);
