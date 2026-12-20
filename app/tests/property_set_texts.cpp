// SPDX-License-Identifier: MIT
// The Property Sets window's cells in the interface's words (mitcad#5575,
// browser/PropertyTexts.hpp):
// - the model's units "mm^2", "mm^3", "deg" and "um" shown as "mm²",
//   "mm³", "°" and "µm" for numbers and quantities, a text's own "^2" kept,
//   and what is typed with ² and ³ sent as the model reads it;
// - the Type column names the standard types in words ("Volume",
//   "Yes/No"), an own type by its own name;
// - the Source column names the sources in words ("Computed", "Entered",
//   "Imported (.ifc)") with the notes, the log keeping the model's words;
// - the design's root level is "Root", as the Browser names it, and other
//   levels keep their titles.
#include "UnitTests.hpp"
#include "browser/PropertyTexts.hpp"

#include <cstdio>

#include <QJsonObject>
#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "property_set_texts.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

// A property as the `property_sets` query gives it.
QJsonObject property(const QString& type, const QString& base, const QString& text, const QString& source) {
  return QJsonObject{{QStringLiteral("type"), type},
                     {QStringLiteral("base"), base},
                     {QStringLiteral("text"), text},
                     {QStringLiteral("source"), source}};
}

QJsonObject level(const QString& kind, const QString& owner, const QString& name) {
  return QJsonObject{
      {QStringLiteral("level"), kind}, {QStringLiteral("owner"), owner}, {QStringLiteral("name"), name}};
}

} // namespace

int propertySetTextsTests() {
  using namespace mitcad;

  // The unit text: the computed Volume and Area of the reported window.
  const QJsonObject volume = property(QStringLiteral("volume"), QStringLiteral("volume"),
                                      QStringLiteral("84000 mm^3"), QStringLiteral("computed"));
  const QJsonObject area = property(QStringLiteral("area"), QStringLiteral("area"), QStringLiteral("20600 mm^2"),
                                    QStringLiteral("computed"));
  CHECK(propertyShownValue(volume) == QStringLiteral("84000 mm³"));
  CHECK(propertyShownValue(area) == QStringLiteral("20600 mm²"));
  CHECK(!propertyShownValue(volume).contains(QLatin1Char('^')));
  // Grouped and in other units.
  CHECK(propertyShownUnits(QStringLiteral("1,234.5 in^2"), QStringLiteral("area")) ==
        QStringLiteral("1,234.5 in²"));
  CHECK(propertyShownUnits(QStringLiteral("0.5 m^3"), QStringLiteral("volume")) == QStringLiteral("0.5 m³"));
  // A number's label of an own type.
  CHECK(propertyShownUnits(QStringLiteral("7850 kg/m^3"), QStringLiteral("number")) ==
        QStringLiteral("7850 kg/m³"));
  // Angles in degrees, micrometres with their sign.
  CHECK(propertyShownUnits(QStringLiteral("90 deg"), QStringLiteral("angle")) == QStringLiteral("90°"));
  CHECK(propertyShownUnits(QStringLiteral("5 um"), QStringLiteral("length")) == QStringLiteral("5 µm"));
  // A length and a mass keep theirs.
  CHECK(propertyShownUnits(QStringLiteral("12.46 mm"), QStringLiteral("length")) == QStringLiteral("12.46 mm"));
  CHECK(propertyShownUnits(QStringLiteral("1234.5 kg"), QStringLiteral("mass")) == QStringLiteral("1234.5 kg"));
  // A text is as written, "^2" and "deg" too.
  CHECK(propertyShownUnits(QStringLiteral("x^2 at 5 deg"), QStringLiteral("text")) == QStringLiteral("x^2 at 5 deg"));
  // A value that refers to a parameter (mitcad#5434) is not touched.
  CHECK(propertyShownUnits(QStringLiteral("{param:Area}"), QStringLiteral("area")) == QStringLiteral("{param:Area}"));
  // Typed back as the model reads it.
  CHECK(propertyTypedUnits(QStringLiteral("21000 mm²"), QStringLiteral("area")) == QStringLiteral("21000 mm^2"));
  CHECK(propertyTypedUnits(QStringLiteral("1.5 m³"), QStringLiteral("volume")) == QStringLiteral("1.5 m^3"));
  CHECK(propertyTypedUnits(QStringLiteral("45°"), QStringLiteral("angle")) == QStringLiteral("45°"));
  CHECK(propertyTypedUnits(QStringLiteral("m²"), QStringLiteral("text")) == QStringLiteral("m²"));
  // Shown and typed back give the model's text again.
  CHECK(propertyTypedUnits(propertyShownValue(area), QStringLiteral("area")) == QStringLiteral("20600 mm^2"));

  // The Type labels: the standard types in words, an own type by its name.
  CHECK(propertyTypeLabel(QStringLiteral("volume")) == QStringLiteral("Volume"));
  CHECK(propertyTypeLabel(QStringLiteral("area")) == QStringLiteral("Area"));
  CHECK(propertyTypeLabel(QStringLiteral("text")) == QStringLiteral("Text"));
  CHECK(propertyTypeLabel(QStringLiteral("boolean")) == QStringLiteral("Yes/No"));
  CHECK(propertyTypeLabel(QStringLiteral("integer")) == QStringLiteral("Integer"));
  CHECK(propertyTypeLabel(QStringLiteral("date")) == QStringLiteral("Date"));
  CHECK(propertyTypeLabel(QStringLiteral("FireRating")) == QStringLiteral("FireRating"));

  // The Source labels, with the notes; the log's words stay the model's.
  CHECK(propertySourceText(volume) == QStringLiteral("Computed"));
  CHECK(propertySourceLog(volume) == QStringLiteral("computed"));
  CHECK(propertySourceLabel(QStringLiteral("user")) == QStringLiteral("Entered"));
  CHECK(propertySourceLabel(QStringLiteral("library")) == QStringLiteral("Library"));
  CHECK(propertySourceLabel(QStringLiteral("ifc")) == QStringLiteral("Imported (.ifc)"));
  CHECK(propertySourceLabel(QStringLiteral("linked")) == QStringLiteral("Linked design"));
  QJsonObject inherited = property(QStringLiteral("text"), QStringLiteral("text"), QStringLiteral("EI30"),
                                   QStringLiteral("user"));
  inherited.insert(QStringLiteral("inherited"), true);
  CHECK(propertySourceText(inherited) == QStringLiteral("Entered, inherited"));
  CHECK(propertySourceLog(inherited) == QStringLiteral("user, inherited"));
  QJsonObject edited = property(QStringLiteral("text"), QStringLiteral("text"), QStringLiteral("R-2"),
                                QStringLiteral("ifc"));
  edited.insert(QStringLiteral("edited"), true);
  CHECK(propertySourceText(edited) == QStringLiteral("Imported (.ifc), edited"));
  QJsonObject standing = property(QStringLiteral("text"), QStringLiteral("text"), QString(), QStringLiteral("user"));
  standing.insert(QStringLiteral("standing"), true);
  CHECK(propertySourceText(standing).isEmpty());

  // The root's name, as in the Browser; the other levels as before.
  CHECK(propertyLevelTitle(level(QStringLiteral("component"), QStringLiteral("C0"), QStringLiteral("Root"))) ==
        QStringLiteral("Root"));
  CHECK(propertyLevelTitle(level(QStringLiteral("component"), QStringLiteral("C0"), QStringLiteral("Bracket"))) ==
        QStringLiteral("Bracket"));
  CHECK(propertyLevelTitle(level(QStringLiteral("component"), QStringLiteral("C3"), QStringLiteral("Wall"))) ==
        QStringLiteral("Component Wall"));
  CHECK(propertyLevelTitle(level(QStringLiteral("occurrence"), QStringLiteral("O1"), QStringLiteral("Wall:1"))) ==
        QStringLiteral("Occurrence Wall:1"));
  CHECK(propertyLevelTitle(level(QStringLiteral("body"), QStringLiteral("F2.b0"), QStringLiteral("Panel"))) ==
        QStringLiteral("Panel"));

  return failures;
}
MITCAD_UNIT_TEST(propertySetTextsTests);
