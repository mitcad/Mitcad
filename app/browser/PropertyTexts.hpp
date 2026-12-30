// SPDX-License-Identifier: MIT
#pragma once

#include <QJsonArray>
#include <QJsonObject>
#include <QList>
#include <QPair>
#include <QString>
#include <QStringList>

namespace mitcad {

// What the Property Sets window's table shows of the model's
// `property_sets` answer (mitcad#5575), in the interface's words rather
// than the stored ones. The window's log lines keep the model's words.

// A value of a number or quantity (`base` the property's base type) with
// its unit as the rest of the interface writes it: "84000 mm³", "20600
// mm²", "90°", "5 µm" for the model's "84000 mm^3", "20600 mm^2", "90 deg",
// "5 um". Any other base type's text as it is: a text may hold "^2" of its
// own.
QString propertyShownUnits(const QString& text, const QString& base);
// What is typed into a number's or quantity's value, with the units as
// the model reads them: "²" and "³" written as "^2" and "^3" ("1.5 m²" is
// "1.5 m^2"); "°" and "µm" the model reads as they are. Any other base
// type's text as it is.
QString propertyTypedUnits(const QString& typed, const QString& base);
// A property's value as the table shows it: the model's `text` with
// propertyShownUnits.
QString propertyShownValue(const QJsonObject& property);

// A type in words: a standard type by its name in the interface ("Volume",
// "Yes/No"), an own type by the name the design gave it.
QString propertyTypeLabel(const QString& type);
// Where a value came from, in words: "Entered", "Computed", "Library",
// "Imported (.ifc)", "Linked design"; an unknown source as it is.
QString propertySourceLabel(const QString& source);
// The Source column: the source in words, and whether the value is the
// component's (on an occurrence) or the user changed what its source gave
// ("Entered, inherited", "Imported (.ifc), edited"); empty for a standing
// row that stores nothing yet.
QString propertySourceText(const QJsonObject& property);
// The same with the model's words, for the window's log ("user,
// inherited").
QString propertySourceLog(const QJsonObject& property);

// A level's title row: a body by its name, "Occurrence Wall:1",
// "Component Wall", and the design's root component as the Browser names
// it, "Root" (shownComponentName).
QString propertyLevelTitle(const QJsonObject& level);

// The window's title for the `levels` of the `property_sets` query
// (mitcad#7662), the most specific first: "Property Sets of Wall:1", of a
// component "Property Sets of Wall", of a body with the next level's name
// "Property Sets of Panel in Wall:1", each as the Browser names it;
// "Property Sets" without a level.
QString propertySetsTitle(const QJsonArray& levels);

// The window's dialogs in the same words (mitcad#5598): Add Property's
// Level and Type lists and the Property Types dialog show no stored word;
// each item keeps the stored value it stands for.

// A list item of a dialog: its text, the stored value it stands for (a
// level's owner, a type's name) and, for a type, its base type.
struct PropertyChoice {
  QString text;
  QString value;
  QString base;
};

// The standard types as the model names them (BaseType::as_str), in the
// lists' order.
const QStringList& propertyStandardTypes();
// Add Property's Level list: each level by its title (propertyLevelTitle:
// "Root", "Component Wall", "Occurrence Wall:1", a body by its name), its
// owner the value.
QList<PropertyChoice> propertyLevelChoices(const QJsonArray& levels);
// Add Property's Type list: the standard types in words ("Volume",
// "Yes/No"), then the design's own types (`own`: name and base type) by
// their names. Without own types, the Property Types dialog's Base type
// list.
QList<PropertyChoice> propertyTypeChoices(const QList<QPair<QString, QString>>& own = {});
// A unit alone, an own type's `unit`, as the interface writes it: "mm²",
// "kg/m³", "°", "µm" for the model's "mm^2", "kg/m^3", "deg", "um"; for a
// base type without units as it is.
QString propertyShownUnit(const QString& unit, const QString& base);
// A row of the Property Types dialog's list, a type of the
// `property_types` query: its name, its base in words and its unit, then
// its allowed values ("FireRating (Text): EI30, EI60, EI90", "PanelArea
// (Area, m²)").
QString propertyTypeRow(const QJsonObject& type);

} // namespace mitcad
