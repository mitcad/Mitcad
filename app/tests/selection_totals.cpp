// SPDX-License-Identifier: MIT
// The selection card's totals, Mass and Material (mitcad#4624, MitCad
// Cloud feedback report 1821): the reported pair of edges (2743 mm and
// 2993 mm) gives Total length 5736 mm; every pick counts, past the card's
// eight blocks too; edges and sketch curves, faces, profiles and bodies
// stay apart and are named so when they meet; a body picked with its
// component, or a placement two components share, counts once, and the same
// body at two placements twice; a pick that could not be measured, a body
// without a volume or without a material makes its total unavailable, never
// a total of the rest; Mass and Material of a body and of a component
// (Mixed, none, unavailable); the totals in the design's unit; the
// preference (its defaults, saved and read back as the next start reads it,
// every window told once per change, carried by settings export and import)
// and the lines it leaves out of the card's blocks (Component, Body, Area,
// Volume), with the defaults showing the blocks as before.
#include "UnitTests.hpp"
#include "browser/DocumentSnapshot.hpp"
#include "framework/Selection.hpp"
#include "framework/SelectionCardFields.hpp"
#include "framework/SelectionTotals.hpp"
#include "framework/SettingsTransfer.hpp"

#include <cstdio>

#include <QCoreApplication>
#include <QJsonArray>
#include <QJsonObject>
#include <QObject>
#include <QSettings>
#include <QString>
#include <QStringList>
#include <QTemporaryDir>
#include <QVariant>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "selection_totals.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

using Placed = QVector<QPair<QString, PlacedBodyValues>>;

QString kilograms(double value) { return QString::number(value, 'f', 3) + QStringLiteral(" kg"); }

PlacedBodyValues body(double volume, double area, std::optional<double> mass, const QString& material) {
  PlacedBodyValues values;
  values.volume = volume;
  values.area = area;
  values.mass = mass;
  values.noMaterial = material.isEmpty();
  values.material = material;
  return values;
}

QStringList totalLines(const SelectionTotals& totals, const SelectionCardFields& fields = SelectionCardFields(),
                       const QString& unit = QStringLiteral("mm")) {
  return totals.lines(fields, unit, LengthDisplay::Decimal, kilograms);
}

void lengthTests() {
  // The reported pair of edges.
  SelectionTotals reported;
  reported.addLength(SelectionTotals::Scope::Edges, 2743.0);
  reported.addLength(SelectionTotals::Scope::Edges, 2993.0);
  CHECK(reported.picks(SelectionTotals::Scope::Edges) == 2);
  CHECK(totalLines(reported) == QStringList{QStringLiteral("Total length: <b>5736 mm</b>")});
  // Summed before rounding: three thirds of a millimetre are 1 mm.
  SelectionTotals thirds;
  for (int i = 0; i < 3; ++i) {
    thirds.addLength(SelectionTotals::Scope::Edges, 1.0 / 3.0);
  }
  CHECK(totalLines(thirds) == QStringList{QStringLiteral("Total length: <b>1 mm</b>")});

  // One edge: no total, its block says its length.
  SelectionTotals one;
  one.addLength(SelectionTotals::Scope::Edges, 2743.0);
  CHECK(totalLines(one).isEmpty());

  // Twelve edges: all of them, not the card's first eight.
  SelectionTotals twelve;
  for (int i = 0; i < 12; ++i) {
    twelve.addLength(SelectionTotals::Scope::Edges, 100.5);
  }
  CHECK(totalLines(twelve) == QStringList{QStringLiteral("Total length: <b>1206 mm</b>")});

  // An edge that could not be measured: unavailable, not the others' sum.
  SelectionTotals partly;
  partly.addLength(SelectionTotals::Scope::Edges, 10.0);
  partly.addLength(SelectionTotals::Scope::Edges, std::nullopt);
  CHECK(totalLines(partly) == QStringList{QStringLiteral("Total length: unavailable")});

  // In the design's unit: two 1 in edges.
  SelectionTotals inches;
  inches.addLength(SelectionTotals::Scope::Edges, 25.4);
  inches.addLength(SelectionTotals::Scope::Edges, 25.4);
  CHECK(totalLines(inches, SelectionCardFields(), QStringLiteral("in")) ==
        QStringList{QStringLiteral("Total length: <b>2 in</b>")});

  // Edges and sketch curves each on their own, named so.
  SelectionTotals mixed;
  mixed.addLength(SelectionTotals::Scope::Edges, 10.0);
  mixed.addLength(SelectionTotals::Scope::Edges, 20.0);
  mixed.addLength(SelectionTotals::Scope::Curves, 5.0);
  mixed.addLength(SelectionTotals::Scope::Curves, 7.0);
  CHECK(totalLines(mixed) == (QStringList{QStringLiteral("Total length of edges: <b>30 mm</b>"),
                                          QStringLiteral("Total length of curves: <b>12 mm</b>")}));
  // A single curve beside two edges: only the edges' total, named so.
  SelectionTotals oneCurve;
  oneCurve.addLength(SelectionTotals::Scope::Edges, 10.0);
  oneCurve.addLength(SelectionTotals::Scope::Edges, 20.0);
  oneCurve.addLength(SelectionTotals::Scope::Curves, std::nullopt);
  CHECK(totalLines(oneCurve) == QStringList{QStringLiteral("Total length of edges: <b>30 mm</b>")});

  // Totals hidden: nothing.
  SelectionCardFields hidden;
  hidden.totals = false;
  CHECK(totalLines(reported, hidden).isEmpty());
}

void areaTests() {
  // Two faces.
  SelectionTotals faces;
  faces.addArea(SelectionTotals::Scope::Faces, 100.0);
  faces.addArea(SelectionTotals::Scope::Faces, 250.5);
  CHECK(totalLines(faces) == QStringList{QStringLiteral("Total area: <b>350.5 mm²</b>")});
  SelectionCardFields noArea;
  noArea.area = false;
  CHECK(totalLines(faces, noArea).isEmpty());

  // A face and its body: never one area. Two faces and one body: the faces'
  // total, named as faces'; the body alone has none.
  SelectionTotals faceAndBody;
  faceAndBody.addArea(SelectionTotals::Scope::Faces, 100.0);
  faceAndBody.addArea(SelectionTotals::Scope::Faces, 50.0);
  faceAndBody.addBodies(Placed{{QStringLiteral("F1.b0@"), body(1000.0, 600.0, std::nullopt, QString())}});
  CHECK(totalLines(faceAndBody) == QStringList{QStringLiteral("Total area of faces: <b>150 mm²</b>")});

  // Profiles on their own.
  SelectionTotals profiles;
  profiles.addArea(SelectionTotals::Scope::Profiles, 12.0);
  profiles.addArea(SelectionTotals::Scope::Profiles, 13.0);
  CHECK(totalLines(profiles) == QStringList{QStringLiteral("Total area: <b>25 mm²</b>")});
}

void bodyTests() {
  const QString steel = QStringLiteral("Steel");
  // Two bodies: their area and volume; Mass only when shown.
  SelectionTotals two;
  two.addBodies(Placed{{QStringLiteral("F1.b0@"), body(1000.0, 600.0, 0.5, steel)}});
  two.addBodies(Placed{{QStringLiteral("F2.b0@"), body(2000.0, 900.0, 1.0, steel)}});
  CHECK(totalLines(two) == (QStringList{QStringLiteral("Total area: <b>1500 mm²</b>"),
                                        QStringLiteral("Total volume: <b>3000 mm³</b>")}));
  SelectionCardFields withMass;
  withMass.mass = true;
  withMass.area = false;
  withMass.volume = false;
  CHECK(totalLines(two, withMass) == QStringList{QStringLiteral("Total mass: <b>1.500 kg</b>")});

  // A body picked with its component (the component places it and another
  // body): the body counts once.
  SelectionTotals overlapping;
  overlapping.addBodies(Placed{{QStringLiteral("F1.b0@O1"), body(1000.0, 600.0, 0.5, steel)}});
  overlapping.addBodies(Placed{{QStringLiteral("F1.b0@O1"), body(1000.0, 600.0, 0.5, steel)},
                               {QStringLiteral("F3.b0@O1"), body(500.0, 300.0, 0.25, steel)}});
  withMass.volume = true;
  CHECK(totalLines(overlapping, withMass) == (QStringList{QStringLiteral("Total volume: <b>1500 mm³</b>"),
                                                          QStringLiteral("Total mass: <b>0.750 kg</b>")}));
  // A nested component picked with its parent: its bodies once.
  SelectionTotals nested;
  nested.addBodies(Placed{{QStringLiteral("F1.b0@O1"), body(1000.0, 600.0, 0.5, steel)},
                          {QStringLiteral("F4.b0@O1/O2"), body(100.0, 60.0, 0.05, steel)}});
  nested.addBodies(Placed{{QStringLiteral("F4.b0@O1/O2"), body(100.0, 60.0, 0.05, steel)}});
  CHECK(totalLines(nested, withMass) == (QStringList{QStringLiteral("Total volume: <b>1100 mm³</b>"),
                                                     QStringLiteral("Total mass: <b>0.550 kg</b>")}));

  // The same body at two placements (a component placed twice): twice,
  // each with the material in effect there.
  SelectionTotals placedTwice;
  placedTwice.addBodies(Placed{{QStringLiteral("F1.b0@O1"), body(1000.0, 600.0, 0.5, steel)}});
  placedTwice.addBodies(Placed{{QStringLiteral("F1.b0@O2"), body(1000.0, 600.0, 0.2, QStringLiteral("Oak"))}});
  CHECK(totalLines(placedTwice, withMass) == (QStringList{QStringLiteral("Total volume: <b>2000 mm³</b>"),
                                                          QStringLiteral("Total mass: <b>0.700 kg</b>")}));

  // A body without a material: the total mass is unavailable, not the
  // others' mass and not zero.
  SelectionTotals missing;
  missing.addBodies(Placed{{QStringLiteral("F1.b0@"), body(1000.0, 600.0, 0.5, steel)}});
  missing.addBodies(Placed{{QStringLiteral("F2.b0@"), body(1000.0, 600.0, std::nullopt, QString())}});
  CHECK(totalLines(missing, withMass) ==
        (QStringList{QStringLiteral("Total volume: <b>2000 mm³</b>"),
                     QStringLiteral("Total mass: unavailable (a body has no material)")}));
  // A body whose bodies could not be read: unavailable.
  SelectionTotals unread;
  unread.addBodies(Placed{{QStringLiteral("F1.b0@"), body(1000.0, 600.0, 0.5, steel)}});
  unread.addBodies(std::nullopt);
  CHECK(totalLines(unread, withMass) == (QStringList{QStringLiteral("Total volume: unavailable"),
                                                     QStringLiteral("Total mass: unavailable")}));
  // A surface body (no volume): the volume total is unavailable.
  SelectionTotals sheet;
  PlacedBodyValues surface = body(0.0, 50.0, std::nullopt, QString());
  surface.volume.reset();
  sheet.addBodies(Placed{{QStringLiteral("F1.b0@"), body(1000.0, 600.0, 0.5, steel)}});
  sheet.addBodies(Placed{{QStringLiteral("F2.b0@"), surface}});
  CHECK(totalLines(sheet) == (QStringList{QStringLiteral("Total area: <b>650 mm²</b>"),
                                          QStringLiteral("Total volume: unavailable")}));
  // Two empty components: nothing to add up.
  SelectionTotals empty;
  empty.addBodies(Placed());
  empty.addBodies(Placed());
  CHECK(totalLines(empty, withMass).isEmpty());
}

void massMaterialTests() {
  const auto lines = [](const QVector<PlacedBodyValues>& placed) {
    return placedMassMaterialLines(placed, true, true, kilograms);
  };
  const QString steel = QStringLiteral("Steel");
  // A body with a material.
  CHECK(lines({body(1000.0, 600.0, 0.5, steel)}) ==
        (QStringList{QStringLiteral("Mass: <b>0.500 kg</b>"), QStringLiteral("Material: Steel")}));
  // A body without one: no mass, never the built-in default's.
  CHECK(lines({body(1000.0, 600.0, std::nullopt, QString())}) ==
        (QStringList{QStringLiteral("Mass: unavailable (no material)"), QStringLiteral("Material: none")}));
  // A component of one material.
  CHECK(lines({body(1000.0, 600.0, 0.5, steel), body(500.0, 300.0, 0.25, steel)}) ==
        (QStringList{QStringLiteral("Mass: <b>0.750 kg</b>"), QStringLiteral("Material: Steel")}));
  // A component of several: Mixed.
  CHECK(lines({body(1000.0, 600.0, 0.5, steel), body(500.0, 300.0, 0.1, QStringLiteral("Oak"))}) ==
        (QStringList{QStringLiteral("Mass: <b>0.600 kg</b>"), QStringLiteral("Material: Mixed")}));
  // A component with a body without a material.
  CHECK(lines({body(1000.0, 600.0, 0.5, steel), body(500.0, 300.0, std::nullopt, QString())}) ==
        (QStringList{QStringLiteral("Mass: unavailable (a body has no material)"),
                     QStringLiteral("Material: Mixed")}));
  // A mass the model could not give (a material, no mass).
  CHECK(lines({body(1000.0, 600.0, std::nullopt, steel)}) ==
        (QStringList{QStringLiteral("Mass: unavailable"), QStringLiteral("Material: Steel")}));
  // A material name is text.
  CHECK(placedMassMaterialLines({body(1.0, 1.0, 0.1, QStringLiteral("Nuts & bolts"))}, false, true, kilograms) ==
        QStringList{QStringLiteral("Material: Nuts &amp; bolts")});
  // Only what is shown; nothing for a component without bodies.
  CHECK(placedMassMaterialLines({body(1000.0, 600.0, 0.5, steel)}, true, false, kilograms) ==
        QStringList{QStringLiteral("Mass: <b>0.500 kg</b>")});
  CHECK(lines({}).isEmpty());
}

// The card's blocks with the lines left out, and as before by default.
void blockTests() {
  const QJsonObject measured{{QStringLiteral("length"), 12.5},
                             {QStringLiteral("area"), 100.0},
                             {QStringLiteral("volume"), 1000.0}};
  const QString all = selectionMeasurementText(measured, QStringLiteral("mm"));
  CHECK(all == QStringLiteral("Length: <b>12.5 mm</b><br>Area: <b>100 mm²</b><br>Volume: <b>1000 mm³</b>"));
  MeasurementLines none;
  none.area = false;
  none.volume = false;
  CHECK(selectionMeasurementText(measured, QStringLiteral("mm"), LengthDisplay::Decimal, none) ==
        QStringLiteral("Length: <b>12.5 mm</b>"));
  CHECK(selectionQuantityText(5736.0, 1, QStringLiteral("mm")) == QStringLiteral("5736 mm"));

  // A body's owner lines: Body by default, nothing with it left out.
  DocumentSnapshot snapshot;
  const SelectionItem picked{SelectKind::Body, QStringLiteral("F9.b0"), QString(), QString()};
  CHECK(selectionOwnerText(picked, snapshot) == QStringLiteral("Body"));
  CHECK(selectionOwnerText(picked, snapshot, true, false).isEmpty());

  // A profile: its area for the totals, its Area line where shown.
  const QJsonObject sketch{
      {QStringLiteral("regions"),
       QJsonArray{QJsonObject{{QStringLiteral("key"), QStringLiteral("r1")},
                              {QStringLiteral("area"), 100.0},
                              {QStringLiteral("perimeter"), 40.0}}}}};
  const SelectionItem profile{SelectKind::Profile, QStringLiteral("F1"), QStringLiteral("r1"), QString()};
  const SketchItemCard shown = sketchItemCard(profile, sketch, QStringLiteral("Sketch1"), {}, QStringLiteral("mm"));
  CHECK(shown.measured.value(QStringLiteral("area")).toDouble() == 100.0);
  CHECK(shown.measurements.contains(QStringLiteral("Area")));
  MeasurementLines noArea;
  noArea.area = false;
  const SketchItemCard hidden =
      sketchItemCard(profile, sketch, QStringLiteral("Sketch1"), {}, QStringLiteral("mm"), noArea);
  CHECK(!hidden.measurements.contains(QStringLiteral("Area")));
  CHECK(hidden.measurements.contains(QStringLiteral("Perimeter")));
  CHECK(hidden.measured.value(QStringLiteral("area")).toDouble() == 100.0);
}

QVariant savedValue(const QString& key) {
  QSettings settings;
  settings.sync();
  return settings.value(key);
}

void preferenceTests() {
  int told = 0;
  const QMetaObject::Connection counting =
      QObject::connect(&SelectionCardFieldsNotifier::instance(),
                       &SelectionCardFieldsNotifier::selectionCardFieldsChanged, [&told] { ++told; });
  // The defaults: the card's lines as before and the totals; Mass and
  // Material opt-in; nothing saved.
  const SelectionCardFields defaults;
  CHECK(defaults.component && defaults.body && defaults.area && defaults.volume && defaults.totals);
  CHECK(!defaults.mass && !defaults.material);
  CHECK(defaults.describe() == QStringLiteral("component body area volume totals"));
  CHECK(selectionCardFieldKeys().size() == 7);
  CHECK(selectionCardFieldKeys().first() == QStringLiteral("view/selectionCard/component"));
  for (const QString& key : selectionCardFieldKeys()) {
    CHECK(!QSettings().contains(key));
  }
  CHECK(savedSelectionCardFields() == defaults);
  CHECK(!saveSelectionCardFields(defaults));
  CHECK(told == 0);

  // A body's Mass and Material, no Area or Volume (the reporter's choice):
  // saved as the next start reads it, the windows told once.
  SelectionCardFields chosen;
  chosen.area = false;
  chosen.volume = false;
  chosen.mass = true;
  chosen.material = true;
  CHECK(saveSelectionCardFields(chosen));
  CHECK(told == 1);
  CHECK(savedValue(QStringLiteral("view/selectionCard/mass")).toBool());
  CHECK(!savedValue(QStringLiteral("view/selectionCard/area")).toBool());
  CHECK(savedSelectionCardFields() == chosen);
  CHECK(savedSelectionCardFields().describe() == QStringLiteral("component body mass material totals"));
  CHECK(!saveSelectionCardFields(chosen));
  CHECK(told == 1);

  // Every line hidden.
  SelectionCardFields nothing;
  nothing.component = nothing.body = nothing.area = nothing.volume = nothing.totals = false;
  CHECK(nothing.describe() == QStringLiteral("none"));
  CHECK(saveSelectionCardFields(nothing));
  CHECK(savedSelectionCardFields() == nothing);
  CHECK(told == 2);

  // Back to the defaults (Restore Defaults).
  CHECK(saveSelectionCardFields(SelectionCardFields()));
  CHECK(savedSelectionCardFields() == defaults);
  CHECK(told == 3);

  // Settings export and import carry them, with the other preferences.
  for (const QString& key : selectionCardFieldKeys()) {
    CHECK(settingsGroupOf(key) == QStringLiteral("preferences"));
    QSettings().remove(key);
  }
  QObject::disconnect(counting);
}

} // namespace

int selectionTotalsTests() {
  const QSettings::Format format = QSettings::defaultFormat();
  const QString organization = QCoreApplication::organizationName();
  const QString application = QCoreApplication::applicationName();
  QCoreApplication::setOrganizationName(QStringLiteral("MitcadTest"));
  QCoreApplication::setApplicationName(QStringLiteral("selection_totals"));
  QSettings::setDefaultFormat(QSettings::IniFormat);
  QTemporaryDir directory;
  CHECK(directory.isValid());
  QSettings::setPath(QSettings::IniFormat, QSettings::UserScope, directory.path());

  lengthTests();
  areaTests();
  bodyTests();
  massMaterialTests();
  blockTests();
  preferenceTests();

  QSettings::setDefaultFormat(format);
  QCoreApplication::setOrganizationName(organization);
  QCoreApplication::setApplicationName(application);
  return failures;
}

MITCAD_UNIT_TEST(selectionTotalsTests);
