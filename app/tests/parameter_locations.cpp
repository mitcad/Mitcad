// SPDX-License-Identifier: MIT
// Edit Parameters grouped by model location or by parameter name
// (browser/ParameterLocations, mitcad#3255, GitHub mitcad/Mitcad#957): the
// model's `parameter_locations` answer read into paths; a path's label from
// child to parent and where each name is in it; two placements of a shared
// component kept apart even with the same names; by model location a
// heading per path with the parameters using it (a shared value under both
// of its uses), then the formulas and the other uses, Not Used last; by
// name a heading per parameter with each use once (No uses for none); both
// sorted by their labels in either direction; and the choice kept per
// design by its file, and for the session without one; and which features
// have a value of their own.
#include "UnitTests.hpp"
#include "browser/ParameterLocations.hpp"

#include <cstdio>

#include <QCoreApplication>
#include <QJsonArray>
#include <QJsonObject>
#include <QSettings>
#include <QTemporaryDir>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "parameter_locations.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

QJsonObject place(const char* kind, const char* uid, const char* name, const char* occurrence,
                  const char* feature = nullptr) {
  QJsonObject object{{QStringLiteral("kind"), QLatin1String(kind)},
                     {QStringLiteral("uid"), QLatin1String(uid)},
                     {QStringLiteral("name"), QLatin1String(name)},
                     {QStringLiteral("occurrence"), QLatin1String(occurrence)}};
  if (feature != nullptr) {
    object.insert(QStringLiteral("feature"), QLatin1String(feature));
  }
  return object;
}

// Peg's sketch, extrusion and body under Peg:1 in Asm:1 (O1/O2) or under
// Peg:2 in Frame:1 (O4/O3).
QJsonArray pegPath(const char* peg, const char* parent, const char* occurrence, const char* parentOccurrence) {
  return QJsonArray{place("sketch", "F1", "Sketch1", occurrence, "F1"),
                    place("feature", "F2", "Extrude1", occurrence, "F2"),
                    place("body", "F2.b0", "Pin", occurrence, "F2"),
                    place("component", "C2", peg, occurrence),
                    place("component", "C1", parent, parentOccurrence)};
}

// The paths array of one path. A braced QJsonArray{path} of a single
// QJsonArray copies it on MSVC (the outer array lost) where GCC nests it.
QJsonArray onePath(const QJsonArray& path) {
  QJsonArray paths;
  paths.append(path);
  return paths;
}

QJsonObject reference(const char* kind, const QJsonArray& paths, const char* parameter = nullptr,
                      const char* text = nullptr) {
  QJsonObject object{{QStringLiteral("kind"), QLatin1String(kind)}, {QStringLiteral("paths"), paths}};
  if (parameter != nullptr) {
    object.insert(QStringLiteral("parameter"), QLatin1String(parameter));
    object.insert(QStringLiteral("expression"), QStringLiteral("width / 2"));
  }
  if (text != nullptr) {
    object.insert(QStringLiteral("text"), QLatin1String(text));
  }
  return object;
}

// width: Sketch1's dimension in both placements of Peg, Extrude2's
// distance on Plate's body, Plane1 (no sketch, no body) and depth's
// formula; depth: the configurations; base: only gap's formula; free and
// gap: nothing.
QJsonObject answer() {
  QJsonObject dimension = reference("dimension", QJsonArray{pegPath("Peg:1", "Asm:1", "O1/O2", "O1"),
                                                            pegPath("Peg:2", "Frame:1", "O4/O3", "O4")});
  dimension.insert(QStringLiteral("slot"), QStringLiteral("dimensions[k1].length"));
  dimension.insert(QStringLiteral("own"), true);
  dimension.insert(QStringLiteral("parameter"), QStringLiteral("d1"));
  QJsonObject field = reference("field", onePath(QJsonArray{place("sketch", "F3", "Sketch2", "O5", "F3"),
                                                             place("feature", "F4", "Extrude2", "O5", "F4"),
                                                             place("body", "F4.b0", "Plate", "O5", "F4"),
                                                             place("component", "C4", "Plate:1", "O5")}));
  field.insert(QStringLiteral("slot"), QStringLiteral("extent.distance"));
  field.insert(QStringLiteral("owner_type"), QStringLiteral("extrude"));
  const QJsonObject plane = reference("field", onePath(QJsonArray{place("feature", "F5", "Plane1", "", "F5")}));
  const auto parameter = [](const char* name, const QJsonArray& references) {
    return QJsonObject{{QStringLiteral("name"), QLatin1String(name)}, {QStringLiteral("references"), references}};
  };
  return QJsonObject{
      {QStringLiteral("parameters"),
       QJsonArray{parameter("width", QJsonArray{dimension, field, plane, reference("formula", {}, "depth")}),
                  parameter("depth", QJsonArray{reference("other", {}, nullptr, "the configurations")}),
                  parameter("base", QJsonArray{reference("formula", {}, "gap")}),
                  parameter("gap", QJsonArray{}), parameter("free", QJsonArray{})}}};
}

QStringList labels(const QVector<ParameterHeading>& headings) {
  QStringList out;
  for (const ParameterHeading& heading : headings) {
    out << heading.label;
  }
  return out;
}

const ParameterHeading* heading(const QVector<ParameterHeading>& headings, const QString& label) {
  for (const ParameterHeading& h : headings) {
    if (h.label == label) {
      return &h;
    }
  }
  return nullptr;
}

const QString kPeg1 = QStringLiteral("Sketch1 – Extrude1 – Pin – Peg:1 – Asm:1");
const QString kPeg2 = QStringLiteral("Sketch1 – Extrude1 – Pin – Peg:2 – Frame:1");
const QString kPlate = QStringLiteral("Sketch2 – Extrude2 – Plate – Plate:1");

void readTests() {
  const auto found = readParameterLocations(answer());
  CHECK(found.size() == 5);
  const QVector<ParameterReference> width = found.value(QStringLiteral("width"));
  CHECK(width.size() == 4);
  CHECK(width.at(0).kind == QStringLiteral("dimension"));
  CHECK(width.at(0).own);
  CHECK(width.at(0).paths.size() == 2);
  const ModelPath& first = width.at(0).paths.at(0);
  CHECK(first.size() == 5);
  CHECK(first.at(0).kind == ModelPlace::Kind::Sketch);
  CHECK(first.at(2).kind == ModelPlace::Kind::Body);
  CHECK(first.at(2).feature == QStringLiteral("F2")); // the body's creating feature
  CHECK(first.at(3).kind == ModelPlace::Kind::Component);
  CHECK(first.at(3).occurrence == QStringLiteral("O1/O2"));
  CHECK(first.at(3).feature.isEmpty());
  CHECK(modelPathLabel(first) == kPeg1);
  // Each name's place in the label.
  const QVector<QPair<int, int>> spans = modelPathSpans(first);
  CHECK(spans.size() == 5);
  for (int i = 0; i < spans.size(); ++i) {
    CHECK(kPeg1.mid(spans.at(i).first, spans.at(i).second) == first.at(i).name);
  }
  // Two placements: two keys, even with the same names.
  ModelPath same = width.at(0).paths.at(1);
  CHECK(modelPathKey(same) != modelPathKey(first));
  same[3].name = first.at(3).name;
  same[4].name = first.at(4).name;
  CHECK(modelPathLabel(same) == modelPathLabel(first));
  CHECK(modelPathKey(same) != modelPathKey(first));
  // A formula and another use: no path, in words.
  CHECK(width.at(3).kind == QStringLiteral("formula"));
  CHECK(width.at(3).paths.isEmpty());
  CHECK(!width.at(3).words.isEmpty());
  CHECK(found.value(QStringLiteral("free")).isEmpty());
}

// A feature's own fields are its values; a dimension of the sketch it uses,
// a feature no field names and a formula give it none.
void valueTests() {
  QJsonArray box;
  box.append(place("feature", "F3", "Box1", "", "F3"));
  QJsonArray sketch;
  sketch.append(place("sketch", "F1", "Sketch1", "", "F1"));
  sketch.append(place("feature", "F2", "Loft1", "", "F2"));
  QJsonArray references;
  references.append(reference("dimension", onePath(sketch), "d1"));
  references.append(reference("field", onePath(box), "width"));
  references.append(reference("formula", QJsonArray(), "depth"));
  QJsonObject width{{QStringLiteral("name"), QStringLiteral("width")}, {QStringLiteral("references"), references}};
  QJsonArray parameters;
  parameters.append(width);
  const auto found = readParameterLocations(QJsonObject{{QStringLiteral("parameters"), parameters}});
  CHECK(featureHasValues(found, QStringLiteral("F3")));
  CHECK(!featureHasValues(found, QStringLiteral("F2"))); // its sketch's dimension
  CHECK(!featureHasValues(found, QStringLiteral("F4"))); // none at all
  CHECK(!featureHasValues({}, QStringLiteral("F3")));
}

void locationTests() {
  const auto found = readParameterLocations(answer());
  const QStringList names{QStringLiteral("width"), QStringLiteral("depth"), QStringLiteral("base"),
                          QStringLiteral("gap"), QStringLiteral("free")};
  const QVector<ParameterHeading> up = locationHeadings(names, found, Qt::AscendingOrder);
  // The paths sorted by label, then the formulas, the other uses, Not Used.
  const QStringList shown = labels(up);
  CHECK(shown.size() == 8);
  CHECK(shown.mid(0, 4) == (QStringList{QStringLiteral("Plane1"), kPeg1, kPeg2, kPlate}));
  CHECK(up.at(4).kind == ParameterHeading::Kind::Formula);
  CHECK(up.at(5).kind == ParameterHeading::Kind::Formula);
  CHECK(up.at(6).kind == ParameterHeading::Kind::Other);
  CHECK(up.last().kind == ParameterHeading::Kind::NotUsed);
  CHECK(up.last().label == notUsedLabel());
  CHECK(up.last().parameters == (QStringList{QStringLiteral("gap"), QStringLiteral("free")}));
  // The shared value under both of Peg's placements and under Plate's.
  for (const QString& label : {kPeg1, kPeg2, kPlate, QStringLiteral("Plane1")}) {
    const ParameterHeading* h = heading(up, label);
    CHECK(h != nullptr && h->parameters == QStringList{QStringLiteral("width")});
    CHECK(h != nullptr && h->kind == ParameterHeading::Kind::Path && !h->path.isEmpty());
  }
  // A parameter referenced only from another formula: under that formula.
  bool baseUnderFormula = false;
  for (const ParameterHeading& h : up) {
    if (h.kind == ParameterHeading::Kind::Formula && h.parameters == QStringList{QStringLiteral("base")}) {
      baseUnderFormula = true;
    }
  }
  CHECK(baseUnderFormula);
  // Descending: the paths in the reverse order, the rest after them.
  const QStringList down = labels(locationHeadings(names, found, Qt::DescendingOrder));
  CHECK(down.mid(0, 4) == (QStringList{kPlate, kPeg2, kPeg1, QStringLiteral("Plane1")}));
  CHECK(down.last() == notUsedLabel());
  // The scope's names only; nothing unused: no Not Used.
  const QVector<ParameterHeading> one = locationHeadings({QStringLiteral("depth")}, found, Qt::AscendingOrder);
  CHECK(one.size() == 1);
  CHECK(one.first().kind == ParameterHeading::Kind::Other);
}

void nameTests() {
  const auto found = readParameterLocations(answer());
  const QStringList names{QStringLiteral("width"), QStringLiteral("free")};
  const QVector<ParameterHeading> up = nameHeadings(names, found, Qt::AscendingOrder);
  CHECK(up.size() == 2);
  CHECK(up.at(0).label == QStringLiteral("width"));
  CHECK(up.at(0).kind == ParameterHeading::Kind::Parameter);
  // Each use path once, sorted, then the formula.
  QStringList uses;
  for (const ParameterHeading::Use& use : up.at(0).uses) {
    uses << use.label;
  }
  CHECK(uses.size() == 5);
  CHECK(uses.mid(0, 4) == (QStringList{QStringLiteral("Plane1"), kPeg1, kPeg2, kPlate}));
  CHECK(up.at(0).uses.last().kind == ParameterHeading::Kind::Formula);
  CHECK(!up.at(0).uses.at(1).detail.isEmpty()); // the use in words
  // Unused: no use.
  CHECK(up.at(1).uses.isEmpty());
  CHECK(!noUsesLabel().isEmpty());
  // Descending.
  const QVector<ParameterHeading> down = nameHeadings(names, found, Qt::DescendingOrder);
  CHECK(down.at(0).uses.at(0).label == kPlate);
  CHECK(down.at(0).uses.at(3).label == QStringLiteral("Plane1"));
  CHECK(down.at(0).uses.last().kind == ParameterHeading::Kind::Formula);
}

void choiceTests() {
  CHECK(ParameterGroupingChoice().text() == QStringLiteral("none user"));
  for (const char* text : {"none user", "location user", "location all", "name user", "name all", "none all"}) {
    CHECK(ParameterGroupingChoice::fromText(QLatin1String(text)).text() == QLatin1String(text));
  }
  CHECK(ParameterGroupingChoice::fromText(QStringLiteral("nonsense")) == ParameterGroupingChoice());

  QTemporaryDir directory;
  CHECK(directory.isValid());
  const QString organization = QCoreApplication::organizationName();
  const QString application = QCoreApplication::applicationName();
  const QSettings::Format format = QSettings::defaultFormat();
  QCoreApplication::setOrganizationName(QStringLiteral("MitcadParameterGroupingTest"));
  QCoreApplication::setApplicationName(QStringLiteral("MitcadParameterGroupingTest"));
  QSettings::setDefaultFormat(QSettings::IniFormat);
  QSettings::setPath(QSettings::IniFormat, QSettings::UserScope, directory.path());
  {
    QSettings settings;
    settings.clear();
    settings.sync();
  }
  // Two designs with their own choices, by their files (a restart reads
  // them from the settings again).
  ParameterGroupingChoice first;
  first.grouping = ParameterGrouping::Location;
  first.scope = ParameterGroupScope::All;
  ParameterGroupingChoice second;
  second.grouping = ParameterGrouping::Name;
  first.save(QStringLiteral("/designs/a.mitcad"), QStringLiteral("doc-1"));
  second.save(QStringLiteral("/designs/b.mitcad"), QStringLiteral("doc-2"));
  CHECK(ParameterGroupingChoice::load(QStringLiteral("/designs/a.mitcad"), QStringLiteral("doc-9")) == first);
  CHECK(ParameterGroupingChoice::load(QStringLiteral("/designs/b.mitcad"), QStringLiteral("doc-8")) == second);
  CHECK(ParameterGroupingChoice::load(QStringLiteral("/designs/c.mitcad"), QStringLiteral("doc-1")) ==
        ParameterGroupingChoice());
  // Without a file: for the session, by the design's id.
  second.save(QString(), QStringLiteral("doc-3"));
  CHECK(ParameterGroupingChoice::load(QString(), QStringLiteral("doc-3")) == second);
  CHECK(ParameterGroupingChoice::load(QString(), QStringLiteral("doc-4")) == ParameterGroupingChoice());
  {
    QSettings settings;
    settings.clear();
    settings.sync();
  }
  QCoreApplication::setOrganizationName(organization);
  QCoreApplication::setApplicationName(application);
  QSettings::setDefaultFormat(format);
}

} // namespace

int parameterLocationsTests() {
  readTests();
  valueTests();
  locationTests();
  nameTests();
  choiceTests();
  return failures;
}
MITCAD_UNIT_TEST(parameterLocationsTests);
