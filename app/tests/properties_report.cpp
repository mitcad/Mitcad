// SPDX-License-Identifier: MIT
// The Properties window's report (mitcad#1816): bodies named by their
// component, "No material" without a mass, equal bodies merged into one
// row (the same size and volume, the same placed part, or the same body
// placed twice), the summary of several bodies, even units, a number and
// its unit kept on one line (mitcad#7582) and the text Copy puts on the
// clipboard.
#include "UnitTests.hpp"
#include "commands/PropertiesReport.hpp"
#include "framework/LengthUnits.hpp"

#include <array>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <utility>

#include <QJsonArray>
#include <QJsonObject>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "properties_report.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

QJsonArray xyz(double x, double y, double z) {
  QJsonArray a;
  a.append(x);
  a.append(y);
  a.append(z);
  return a;
}

// A box body from `min` to `max` with a material (empty: none set) of
// `density` g/cm³, called `materialName` in the answer when one is given.
QJsonObject box(const QString& uid, const QString& name, const QString& material, double density,
                std::array<double, 3> min, std::array<double, 3> max, const QString& materialName = QString()) {
  const double volume = (max[0] - min[0]) * (max[1] - min[1]) * (max[2] - min[2]);
  QJsonObject body{{QStringLiteral("uid"), uid},
                   {QStringLiteral("name"), name},
                   {QStringLiteral("material"), material.isEmpty() ? QStringLiteral("steel") : material},
                   {QStringLiteral("density"), material.isEmpty() ? 7.85 : density},
                   {QStringLiteral("volume"), volume},
                   {QStringLiteral("area"), 2.0 * ((max[0] - min[0]) * (max[1] - min[1]) +
                                                   (max[1] - min[1]) * (max[2] - min[2]) +
                                                   (max[0] - min[0]) * (max[2] - min[2]))},
                   {QStringLiteral("mass"), volume * (material.isEmpty() ? 7.85 : density) * 1e-6},
                   {QStringLiteral("center_of_mass"),
                    xyz((min[0] + max[0]) / 2, (min[1] + max[1]) / 2, (min[2] + max[2]) / 2)},
                   {QStringLiteral("principal_moments"), xyz(1, 2, 3)},
                   {QStringLiteral("bbox"), QJsonObject{{QStringLiteral("min"), xyz(min[0], min[1], min[2])},
                                                        {QStringLiteral("max"), xyz(max[0], max[1], max[2])}}},
                   {QStringLiteral("faces"), 6},
                   {QStringLiteral("edges"), 12},
                   {QStringLiteral("vertices"), 8}};
  if (material.isEmpty()) {
    body.insert(QStringLiteral("no_material"), true);
  }
  if (!materialName.isEmpty()) {
    body.insert(QStringLiteral("material_name"), materialName);
  }
  return body;
}

// A text the window shows, each "_" the nonbreaking space it has there.
QString kept(const char* text) { return QString::fromUtf8(text).replace(QLatin1Char('_'), QChar(0x00A0)); }

bool nearly(double a, double b) { return std::abs(a - b) <= 1e-9; }

// A metric design in mm, as the window shows it by default.
const PropertiesUnits kMm{QStringLiteral("mm"), PropertiesSystem::Metric, std::nullopt};

const QHash<QString, QString> kNames{{QStringLiteral("steel"), QStringLiteral("Steel")},
                                     {QStringLiteral("aluminum"), QStringLiteral("Aluminum")}};

void unitTests() {
  CHECK(propertiesMassText(3.6719) == kept("3.672_kg"));
  CHECK(propertiesMassText(17.8038) == kept("17.804_kg"));
  CHECK(propertiesMassText(0.0) == kept("0.000_kg"));
  CHECK(propertiesVolumeText(8000) == kept("8_cm³"));
  CHECK(propertiesVolumeText(5400000) == kept("5.4_dm³"));
  CHECK(propertiesVolumeText(2.5e9) == kept("2.5_m³"));
  CHECK(propertiesAreaText(2400) == kept("24_cm²"));
  CHECK(propertiesAreaText(2720400) == kept("2.72_m²"));
  CHECK(propertiesSizeText({1800, 28, 45}, QStringLiteral("mm")) == kept("1800_×_28_×_45_mm"));
  CHECK(propertiesSizeText({25.4, 50.8, 12.7}, QStringLiteral("in")) == kept("1_×_2_×_0.5_in"));
  CHECK(propertiesPointText({10, 20, 5}, QString()) == kept("(10, 20, 5)_mm"));
  CHECK(propertiesLogText(kept("8_cm³, 24_cm², 1_×_2")) == QStringLiteral("8 cm3, 24 cm2, 1 x 2"));
  // Imperial (mitcad#2905): lb, in³ below a cubic foot, in² below a square
  // foot, lb/in³ and lb in².
  const PropertiesSystem imperial = PropertiesSystem::Imperial;
  CHECK(propertiesMassText(0.45359237, imperial) == kept("1.000_lb"));
  CHECK(propertiesVolumeText(16387.064, imperial) == kept("1_in³"));
  CHECK(propertiesVolumeText(609.6 * 609.6 * 609.6, imperial) == kept("8_ft³"));
  CHECK(propertiesAreaText(6 * 645.16, imperial) == kept("6_in²"));
  CHECK(propertiesAreaText(6 * 609.6 * 609.6, imperial) == kept("24_ft²"));
  CHECK(propertiesDensityText(7.85) == kept("7.85_g/cm³"));
  CHECK(propertiesDensityText(7.85, PropertiesDensityUnit::PoundsPerCubicInch) == kept("0.2836_lb/in³"));
  CHECK(propertiesMomentsText({1, 2, 3}) == kept("1, 2, 3_kg_mm²"));
  // 1 lb in² is 0.45359237 kg times 645.16 mm².
  CHECK(propertiesMomentsText({292.639653, 0, 0}, imperial) == kept("1, 0, 0_lb_in²"));
  // The units of each choice: a design's own length unit where its system
  // is the one chosen, else mm or in.
  const PropertiesUnits design = propertiesUnits(PropertiesUnitChoice::Design, QStringLiteral("in"), imperial);
  CHECK(design.length == QStringLiteral("in") && design.system == imperial);
  const PropertiesUnits metric = propertiesUnits(PropertiesUnitChoice::Metric, QStringLiteral("in"), imperial);
  CHECK(metric.length == QStringLiteral("mm") && metric.system == PropertiesSystem::Metric);
  const PropertiesUnits feet = propertiesUnits(PropertiesUnitChoice::Imperial, QStringLiteral("ft"), imperial);
  CHECK(feet.length == QStringLiteral("ft") && feet.system == imperial);
  const PropertiesUnits inches =
      propertiesUnits(PropertiesUnitChoice::Imperial, QStringLiteral("cm"), PropertiesSystem::Metric);
  CHECK(inches.length == QStringLiteral("in") && inches.system == imperial);
  const PropertiesUnits centimetres =
      propertiesUnits(PropertiesUnitChoice::Metric, QStringLiteral("cm"), PropertiesSystem::Metric);
  CHECK(centimetres.length == QStringLiteral("cm") && centimetres.system == PropertiesSystem::Metric);
  const PropertiesUnits plain = propertiesUnits(PropertiesUnitChoice::Design, QString(), PropertiesSystem::Metric);
  CHECK(plain.length == QStringLiteral("mm") && plain.system == PropertiesSystem::Metric);
  // Each choice starts masses and densities at its system's pair.
  CHECK(design.mass == PropertiesMassUnit::Pounds && design.density == PropertiesDensityUnit::PoundsPerCubicInch);
  CHECK(metric.mass == PropertiesMassUnit::Kilograms &&
        metric.density == PropertiesDensityUnit::GramsPerCubicCentimetre);
  CHECK(inches.mass == PropertiesMassUnit::Pounds && inches.density == PropertiesDensityUnit::PoundsPerCubicInch);
  // Units of their own (mitcad#7415), before rounding: a pound is 453.59237
  // g and 16 oz, 1 g/cm³ is 1000 kg/m³, and a cubic foot is 1728 in³.
  CHECK(nearly(propertiesMassIn(0.45359237, PropertiesMassUnit::Grams), 453.59237));
  CHECK(nearly(propertiesMassIn(0.45359237, PropertiesMassUnit::Ounces), 16.0));
  CHECK(nearly(propertiesMassIn(0.45359237, PropertiesMassUnit::Pounds), 1.0));
  CHECK(nearly(propertiesDensityIn(1.0, PropertiesDensityUnit::KilogramsPerCubicMetre), 1000.0));
  CHECK(nearly(propertiesDensityIn(1.0, PropertiesDensityUnit::PoundsPerCubicFoot),
               1728.0 * propertiesDensityIn(1.0, PropertiesDensityUnit::PoundsPerCubicInch)));
}

// Mass and Density chosen on their own (mitcad#7415) for a metric design's
// plate, two merged cubes and a box without a material: in every pairing
// the summary, the rows, a row's details and Copy show the two units chosen
// and everything else as in the design's units.
void massDensityUnitTests() {
  QJsonArray bodies;
  bodies.append(box(QStringLiteral("F1.b0"), QStringLiteral("Body1"), QStringLiteral("aluminum"), 2.7, {0, 0, 0},
                    {100, 50, 5}));
  bodies.append(box(QStringLiteral("F2.b0"), QStringLiteral("Body2"), QStringLiteral("steel"), 7.85, {0, 0, 5},
                    {20, 20, 25}));
  bodies.append(box(QStringLiteral("F3.b0"), QStringLiteral("Body3"), QStringLiteral("steel"), 7.85, {40, 0, 5},
                    {60, 20, 25}));
  bodies.append(
      box(QStringLiteral("F4.b0"), QStringLiteral("Body4"), QString(), 0.0, {70, 0, 5}, {80, 20, 35}));
  const PropertiesReport report = propertiesReport(QJsonObject{{QStringLiteral("bodies"), bodies}}, kNames);
  // The three with a material together, and one cube.
  const std::array<std::pair<QString, QString>, 4> masses{{
      {kept("193.100_g"), kept("62.800_g")},
      {kept("0.193_kg"), kept("0.063_kg")},
      {kept("6.811_oz"), kept("2.215_oz")},
      {kept("0.426_lb"), kept("0.138_lb")},
  }};
  const std::array<QString, 4> densities{kept("7.85_g/cm³"), kept("7850_kg/m³"),
                                         kept("0.2836_lb/in³"), kept("490.059_lb/ft³")};
  const PropertiesUnits design =
      propertiesUnits(PropertiesUnitChoice::Design, QStringLiteral("mm"), report.designSystem);
  const PropertiesGroups before = propertiesGroups(report.bodies[1], design);
  for (std::size_t m = 0; m < masses.size(); ++m) {
    for (std::size_t d = 0; d < densities.size(); ++d) {
      PropertiesUnits units = design;
      units.mass = kPropertiesMassUnits[m];
      units.density = kPropertiesDensityUnits[d];
      const auto& [total, cube] = masses[m];
      CHECK(propertiesSummaryValues(report.summary, units).value(1).second == total);
      CHECK(propertiesRowCells(report, 1, units) ==
            (QStringList{QStringLiteral("2"), QStringLiteral("Body2, Body3"), QStringLiteral("Steel"), cube,
                         kept("8_cm³"), kept("20_×_20_×_20_mm")}));
      const PropertiesGroups details = propertiesGroups(report.bodies[1], units);
      CHECK(details.physical ==
            (QVector<QPair<QString, QString>>{{QStringLiteral("Material"), QStringLiteral("Steel")},
                                              {QStringLiteral("Density"), densities[d]},
                                              {QStringLiteral("Mass"), cube},
                                              {QStringLiteral("Volume"), kept("8_cm³")},
                                              {QStringLiteral("Area"), kept("24_cm²")}}));
      CHECK(details.place == before.place && details.more == before.more);
      // No mass or density without a material, whatever the units.
      CHECK(propertiesRowCells(report, 2, units).value(3).isEmpty());
      CHECK(propertiesGroups(report.bodies[3], units).physical ==
            propertiesGroups(report.bodies[3], design).physical);
      const QStringList lines = propertiesCopyText(report, units).split(QLatin1Char('\n'));
      CHECK(lines.value(1) == QStringLiteral("Mass\t%1").arg(withPlainSpaces(total)));
      CHECK(lines.value(9) ==
            QStringLiteral("2\tBody2, Body3\tSteel\t%1\t8 cm³\t20 × 20 × 20 mm").arg(withPlainSpaces(cube)));
      // One body's Copy: its density too.
      const PropertiesReport one =
          propertiesReport(QJsonObject{{QStringLiteral("bodies"), QJsonArray{bodies.at(1)}}}, kNames);
      const QStringList copied = propertiesCopyText(one, units).split(QLatin1Char('\n'));
      CHECK(copied.contains(QStringLiteral("Density\t%1").arg(withPlainSpaces(densities[d]))));
      CHECK(copied.contains(QStringLiteral("Mass\t%1").arg(withPlainSpaces(cube))));
    }
  }
}

// A plate of aluminium, two equal steel cubes in other places and a box
// without a material.
void tableTests() {
  QJsonArray bodies;
  bodies.append(box(QStringLiteral("F1.b0"), QStringLiteral("Body1"), QStringLiteral("aluminum"), 2.7, {0, 0, 0},
                    {100, 50, 5}));
  bodies.append(box(QStringLiteral("F2.b0"), QStringLiteral("Body2"), QStringLiteral("steel"), 7.85, {0, 0, 5},
                    {20, 20, 25}));
  bodies.append(box(QStringLiteral("F3.b0"), QStringLiteral("Body3"), QStringLiteral("steel"), 7.85, {40, 0, 5},
                    {60, 20, 25}));
  bodies.append(
      box(QStringLiteral("F4.b0"), QStringLiteral("Body4"), QString(), 0.0, {70, 0, 5}, {80, 20, 35}));
  const PropertiesReport report = propertiesReport(QJsonObject{{QStringLiteral("bodies"), bodies}}, kNames);
  CHECK(report.bodies.size() == 4);
  CHECK(report.rows.size() == 3);
  CHECK(report.rows.size() == 3 && report.rows[1].size() == 2);
  // No material: in words, no mass, out of the total.
  CHECK(!report.bodies[3].hasMaterial);
  CHECK(report.bodies[3].material == QStringLiteral("No material"));
  CHECK(report.bodies[3].mass == 0.0);
  CHECK(report.bodies[0].material == QStringLiteral("Aluminum"));
  const PropertiesSummary& s = report.summary;
  CHECK(s.count == 4);
  CHECK(s.withoutMaterial == 1);
  CHECK(nearly(s.mass, 25000 * 2.7e-6 + 2 * 8000 * 7.85e-6));
  CHECK(nearly(s.volume, 25000 + 16000 + 6000));
  // Weighted by the masses of the bodies with a material.
  const double plate = 25000 * 2.7e-6;
  const double cube = 8000 * 7.85e-6;
  CHECK(s.center.has_value() && nearly((*s.center)[0], (plate * 50 + cube * 10 + cube * 50) / s.mass));
  CHECK(s.hasBox && nearly(s.size[0], 100) && nearly(s.size[1], 50) && nearly(s.size[2], 35));

  const QStringList cube2 = propertiesRowCells(report, 1, kMm);
  CHECK(cube2 == (QStringList{QStringLiteral("2"), QStringLiteral("Body2, Body3"), QStringLiteral("Steel"),
                              kept("0.063_kg"), kept("8_cm³"),
                              kept("20_×_20_×_20_mm")}));
  const QStringList none = propertiesRowCells(report, 2, kMm);
  CHECK(none.size() == 6 && none[2] == QStringLiteral("No material") && none[3].isEmpty());

  // One body's groups: no density, mass or moments without a material.
  const PropertiesGroups groups = propertiesGroups(report.bodies[3], kMm);
  CHECK(groups.physical.size() == 3 && groups.physical[0].second == QStringLiteral("No material"));
  CHECK(groups.place.size() == 2);
  CHECK(groups.more.size() == 1 && groups.more[0].second == QStringLiteral("6 / 12 / 8"));
  const PropertiesGroups steel = propertiesGroups(report.bodies[1], kMm);
  CHECK(steel.more.size() == 2);

  // Copy: the summary, an empty line, the headings and the rows.
  const QStringList lines = propertiesCopyText(report, kMm).split(QLatin1Char('\n'));
  CHECK(lines.size() == 6 + 1 + 1 + 3);
  CHECK(lines.value(0) == QStringLiteral("Bodies\t4"));
  CHECK(lines.value(1) == QStringLiteral("Mass\t0.193 kg"));
  CHECK(lines.value(2) == QStringLiteral("Bodies without material\t1"));
  CHECK(lines.value(6).isEmpty());
  CHECK(lines.value(7) == QStringLiteral("Quantity\tName\tMaterial\tMass\tVolume\tSize"));
  CHECK(lines.value(9) == QStringLiteral("2\tBody2, Body3\tSteel\t0.063 kg\t8 cm³\t20 × 20 × 20 mm"));

  // Materials the user named (mitcad#8208): a copy of Steel and one made
  // from scratch read by those names in the table, a row's details and Copy.
  QJsonArray named;
  named.append(box(QStringLiteral("F1.b0"), QStringLiteral("Body1"), QStringLiteral("steel-copy"), 7.85, {0, 0, 0},
                   {20, 20, 20}, QStringLiteral("Hardware")));
  named.append(box(QStringLiteral("F2.b0"), QStringLiteral("Body2"), QStringLiteral("material-1"), 1.6, {30, 0, 0},
                   {60, 20, 20}, QStringLiteral("CF")));
  const PropertiesReport own = propertiesReport(QJsonObject{{QStringLiteral("bodies"), named}}, kNames);
  const QStringList ownLines = propertiesCopyText(own, kMm).split(QLatin1Char('\n'));
  const QStringList expected{QStringLiteral("Hardware"), QStringLiteral("CF")};
  CHECK(own.rows.size() == 2);
  for (int row = 0; row < static_cast<int>(own.rows.size()); ++row) {
    const QString name = expected.value(row);
    CHECK(propertiesRowCells(own, row, kMm).value(2) == name);
    const PropertiesBody& first =
        own.bodies[static_cast<std::size_t>(own.rows[static_cast<std::size_t>(row)].front())];
    CHECK(propertiesGroups(first, kMm).physical[0].second == name);
    const QString copied = ownLines.value(ownLines.size() - static_cast<int>(own.rows.size()) + row);
    CHECK(copied.split(QLatin1Char('\t')).value(2) == name);
  }
}

// Names: the component's, with the body's only when it has more than one;
// a body placed twice, and equal placed parts turned another way, are
// one row; another part of the same size is not.
void mergeTests() {
  QJsonObject a = box(QStringLiteral("F2.b0"), QStringLiteral("Body1"), QStringLiteral("steel"), 7.85, {0, 0, 0},
                      {1800, 28, 45});
  a.insert(QStringLiteral("component_name"), QStringLiteral("Planed timber"));
  a.insert(QStringLiteral("component_bodies"), 1);
  a.insert(QStringLiteral("occurrence"), QStringLiteral("Frame:1/Planed timber:1"));
  a.insert(QStringLiteral("path"), QStringLiteral("O1/O2"));
  a.insert(QStringLiteral("part"), QStringLiteral("{\"source\":\"S1\"}#0"));
  QJsonObject turned = box(QStringLiteral("F5.b0"), QStringLiteral("Body1"), QStringLiteral("steel"), 7.85,
                           {0, 0, 0}, {28, 1800, 45});
  turned.insert(QStringLiteral("component_name"), QStringLiteral("Planed timber 2"));
  turned.insert(QStringLiteral("component_bodies"), 1);
  turned.insert(QStringLiteral("part"), QStringLiteral("{\"source\":\"S1\"}#0"));
  QJsonObject again = a;
  again.insert(QStringLiteral("path"), QStringLiteral("O1/O3"));
  again.insert(QStringLiteral("bbox"), QJsonObject{{QStringLiteral("min"), xyz(0, 0, 0)},
                                                   {QStringLiteral("max"), xyz(45, 28, 1800)}});
  QJsonObject two = box(QStringLiteral("F7.b1"), QStringLiteral("Body2"), QStringLiteral("steel"), 7.85, {0, 0, 0},
                        {28, 1800, 45});
  two.insert(QStringLiteral("component_name"), QStringLiteral("Bracket"));
  two.insert(QStringLiteral("component_bodies"), 2);
  QJsonArray bodies;
  bodies.append(a);
  bodies.append(turned);
  bodies.append(again);
  bodies.append(two);
  const PropertiesReport report = propertiesReport(QJsonObject{{QStringLiteral("bodies"), bodies}}, kNames);
  CHECK(report.bodies[0].name == QStringLiteral("Planed timber"));
  CHECK(report.bodies[0].logName == QStringLiteral("Body1 in Frame:1/Planed timber:1"));
  CHECK(report.bodies[3].name == QStringLiteral("Bracket (Body2)"));
  CHECK(report.bodies[0].path == QStringLiteral("O1/O2"));
  // a, turned (the same part) and again (the same body): one row; the
  // bracket's body, the size of the turned one but no part, compares its
  // size with the row's first and stays apart.
  CHECK(report.rows.size() == 2 && report.rows[0].size() == 3);
  // Another volume never merges: one beyond a millionth of the body's
  // 2 268 cm³ (1 mm³ is within it).
  PropertiesBody other = report.bodies[0];
  other.volume += 10.0;
  CHECK(!propertiesEqual(report.bodies[0], other));
  PropertiesBody aluminium = report.bodies[0];
  aluminium.materialId = QStringLiteral("aluminum");
  CHECK(!propertiesEqual(report.bodies[0], aluminium));
  // Without a part or the same body, the size along the axes decides.
  PropertiesBody plain = report.bodies[2];
  plain.uid = QStringLiteral("F9.b0");
  plain.part.clear();
  CHECK(!propertiesEqual(report.bodies[0], plain));
  plain.size = report.bodies[0].size;
  plain.size[2] += 0.5e-6;
  CHECK(propertiesEqual(report.bodies[0], plain));
}

// One body: Copy gives its name and its groups' rows.
void oneBodyTests() {
  QJsonArray bodies;
  bodies.append(box(QStringLiteral("F1.b0"), QStringLiteral("Body1"), QStringLiteral("steel"), 7.85, {0, 0, 0},
                    {20, 20, 20}));
  const PropertiesReport report = propertiesReport(QJsonObject{{QStringLiteral("bodies"), bodies}}, kNames);
  const QStringList lines = propertiesCopyText(report, kMm).split(QLatin1Char('\n'));
  CHECK(lines.value(0) == QStringLiteral("Body1"));
  CHECK(lines.value(1) == QStringLiteral("Material\tSteel"));
  CHECK(lines.contains(QStringLiteral("Mass\t0.063 kg")));
  CHECK(lines.contains(QStringLiteral("Bounding Box\t20 × 20 × 20 mm")));

  // Its material's name (mitcad#8208): the one the user gave; a built-in's as
  // the language shows it, not as the model stores it; the id only where the
  // answer has no name; and no material in words.
  const QHash<QString, QString> translated{{QStringLiteral("steel"), QStringLiteral("Stahl")}};
  struct Case {
    QString id;
    QString name;
    QString shown;
  };
  const std::array<Case, 5> cases{{
      {QStringLiteral("steel-copy"), QStringLiteral("Hardware"), QStringLiteral("Hardware")},
      {QStringLiteral("material-1"), QStringLiteral("CF"), QStringLiteral("CF")},
      {QStringLiteral("steel"), QStringLiteral("Steel"), QStringLiteral("Stahl")},
      {QStringLiteral("material-2"), QString(), QStringLiteral("material-2")},
      {QString(), QString(), QStringLiteral("No material")},
  }};
  for (const Case& each : cases) {
    const QJsonArray alone{box(QStringLiteral("F1.b0"), QStringLiteral("Body1"), each.id, 7.85, {0, 0, 0},
                               {20, 20, 20}, each.name)};
    const PropertiesReport one = propertiesReport(QJsonObject{{QStringLiteral("bodies"), alone}}, translated);
    CHECK(propertiesGroups(one.bodies.front(), kMm).physical[0].second == each.shown);
    CHECK(propertiesCopyText(one, kMm).split(QLatin1Char('\n')).value(1) == QStringLiteral("Material\t") + each.shown);
  }
}

// A material's rows as the answer gives them.
QJsonArray materialRows(const QString& youngsModulus) {
  return QJsonArray{QJsonObject{{QStringLiteral("key"), QStringLiteral("youngs_modulus")},
                                {QStringLiteral("name"), QStringLiteral("Young's modulus")},
                                {QStringLiteral("group"), QStringLiteral("mechanical")},
                                {QStringLiteral("text"), youngsModulus}}};
}

// The reported case (mitcad#2905): a 1 in steel cube in an inch design
// reads in imperial units by default (1 in³, 6 in², lb, lb/in³, lb in²)
// and in metric ones when Metric is chosen; the report stays the same.
void inchCubeTests() {
  QJsonObject cube = box(QStringLiteral("F1.b0"), QStringLiteral("Body1"), QStringLiteral("steel"), 7.85, {0, 0, 0},
                         {25.4, 25.4, 25.4});
  // m a² / 6 of the cube in kg mm².
  const double moment = 25.4 * 25.4 * 25.4 * 7.85e-6 * 25.4 * 25.4 / 6;
  cube.insert(QStringLiteral("principal_moments"), xyz(moment, moment, moment));
  cube.insert(QStringLiteral("material_properties"), materialRows(QStringLiteral("29007500 psi")));
  cube.insert(QStringLiteral("material_properties_by_units"),
              QJsonObject{{QStringLiteral("metric"), materialRows(QStringLiteral("200000 MPa"))},
                          {QStringLiteral("imperial"), materialRows(QStringLiteral("29007500 psi"))}});
  const QJsonObject answer{{QStringLiteral("bodies"), QJsonArray{cube}},
                           {QStringLiteral("units"), QStringLiteral("imperial")}};
  const PropertiesReport report = propertiesReport(answer, kNames);
  CHECK(report.designSystem == PropertiesSystem::Imperial);

  const PropertiesUnits design =
      propertiesUnits(PropertiesUnitChoice::Design, QStringLiteral("in"), report.designSystem);
  const PropertiesGroups inches = propertiesGroups(report.bodies.front(), design);
  CHECK(inches.physical ==
        (QVector<QPair<QString, QString>>{
            {QStringLiteral("Material"), QStringLiteral("Steel")},
            {QStringLiteral("Density"), kept("0.2836_lb/in³")},
            {QStringLiteral("Young's modulus"), kept("29007500_psi")},
            {QStringLiteral("Mass"), kept("0.284_lb")},
            {QStringLiteral("Volume"), kept("1_in³")},
            {QStringLiteral("Area"), kept("6_in²")},
        }));
  CHECK(inches.place.size() == 2 && inches.place[0].second == kept("(0.5, 0.5, 0.5)_in") &&
        inches.place[1].second == kept("1_×_1_×_1_in"));
  CHECK(inches.more.size() == 2 && inches.more[0].second == kept("0.04727, 0.04727, 0.04727_lb_in²"));

  const PropertiesUnits metric =
      propertiesUnits(PropertiesUnitChoice::Metric, QStringLiteral("in"), report.designSystem);
  const PropertiesGroups millimetres = propertiesGroups(report.bodies.front(), metric);
  CHECK(millimetres.physical ==
        (QVector<QPair<QString, QString>>{
            {QStringLiteral("Material"), QStringLiteral("Steel")},
            {QStringLiteral("Density"), kept("7.85_g/cm³")},
            {QStringLiteral("Young's modulus"), kept("200000_MPa")},
            {QStringLiteral("Mass"), kept("0.129_kg")},
            {QStringLiteral("Volume"), kept("16.387_cm³")},
            {QStringLiteral("Area"), kept("38.71_cm²")},
        }));
  CHECK(millimetres.place.size() == 2 && millimetres.place[0].second == kept("(12.7, 12.7, 12.7)_mm") &&
        millimetres.place[1].second == kept("25.4_×_25.4_×_25.4_mm"));
  CHECK(millimetres.more.size() == 2 && millimetres.more[0].second == kept("13.832, 13.832, 13.832_kg_mm²"));

  // Copy follows the choice; the model's values are untouched.
  const QStringList copied = propertiesCopyText(report, design).split(QLatin1Char('\n'));
  CHECK(copied.contains(QStringLiteral("Volume\t1 in³")));
  CHECK(copied.contains(QStringLiteral("Area\t6 in²")));
  CHECK(copied.contains(QStringLiteral("Mass\t0.284 lb")));
  CHECK(propertiesCopyText(report, metric).split(QLatin1Char('\n')).contains(QStringLiteral("Mass\t0.129 kg")));
  CHECK(copied.contains(QStringLiteral("Young's modulus\t29007500 psi")));
  CHECK(copied.contains(QStringLiteral("Principal Moments\t0.04727, 0.04727, 0.04727 lb in²")));
  CHECK(nearly(report.bodies.front().volume, 25.4 * 25.4 * 25.4));
  CHECK(nearly(report.bodies.front().density, 7.85));

  // A curve's words break between its values, not inside them; a name's own
  // nonbreaking space is copied as it is (mitcad#7582).
  cube.insert(QStringLiteral("name"), kept("Arm_2"));
  cube.remove(QStringLiteral("material_properties_by_units"));
  cube.insert(QStringLiteral("material_properties"),
              materialRows(QStringLiteral("250 MPa at a strain of 0.002 to 360 MPa at 0.05")));
  const PropertiesReport curve = propertiesReport(QJsonObject{{QStringLiteral("bodies"), QJsonArray{cube}}}, kNames);
  CHECK(propertiesGroups(curve.bodies.front(), kMm).physical.value(2).second ==
        kept("250_MPa at a strain of 0.002 to 360_MPa at 0.05"));
  CHECK(propertiesCopyText(curve, kMm).startsWith(kept("Arm_2\nMaterial\tSteel\n")));
}

// Several bodies of a metric design: metric by default, Imperial in the
// summary, the rows, a row's details and Copy; the rows, their bodies and
// a body without a material (no mass, density or moments) stay as they
// are.
void overrideTests() {
  QJsonArray bodies;
  bodies.append(box(QStringLiteral("F1.b0"), QStringLiteral("Body1"), QStringLiteral("aluminum"), 2.7, {0, 0, 0},
                    {100, 50, 5}));
  bodies.append(box(QStringLiteral("F2.b0"), QStringLiteral("Body2"), QStringLiteral("steel"), 7.85, {0, 0, 5},
                    {20, 20, 25}));
  bodies.append(box(QStringLiteral("F3.b0"), QStringLiteral("Body3"), QStringLiteral("steel"), 7.85, {40, 0, 5},
                    {60, 20, 25}));
  bodies.append(
      box(QStringLiteral("F4.b0"), QStringLiteral("Body4"), QString(), 0.0, {70, 0, 5}, {80, 20, 35}));
  const QJsonObject answer{{QStringLiteral("bodies"), bodies}, {QStringLiteral("units"), QStringLiteral("metric")}};
  const PropertiesReport report = propertiesReport(answer, kNames);
  CHECK(report.designSystem == PropertiesSystem::Metric);
  const PropertiesUnits design =
      propertiesUnits(PropertiesUnitChoice::Design, QStringLiteral("mm"), report.designSystem);
  CHECK(design.length == QStringLiteral("mm") && design.system == PropertiesSystem::Metric);
  const PropertiesUnits imperial =
      propertiesUnits(PropertiesUnitChoice::Imperial, QStringLiteral("mm"), report.designSystem);
  CHECK(report.rows.size() == 3 && report.rows[1].size() == 2);

  const QStringList cubes = propertiesRowCells(report, 1, imperial);
  CHECK(cubes == (QStringList{QStringLiteral("2"), QStringLiteral("Body2, Body3"), QStringLiteral("Steel"),
                              kept("0.138_lb"), kept("0.488_in³"),
                              kept("0.7874_×_0.7874_×_0.7874_in")}));
  const QStringList none = propertiesRowCells(report, 2, imperial);
  CHECK(none.size() == 6 && none[2] == QStringLiteral("No material") && none[3].isEmpty());

  const QVector<QPair<QString, QString>> summary = propertiesSummaryValues(report.summary, imperial);
  CHECK(summary.size() == 6 && summary[1].second == kept("0.426_lb") &&
        summary[3].second == kept("2.868_in³") &&
        summary[5].second == kept("3.937_×_1.9685_×_1.378_in"));

  // A row's details: imperial values; none of a mass without a material.
  const PropertiesGroups steel = propertiesGroups(report.bodies[1], imperial);
  CHECK(steel.physical.size() == 5 && steel.physical[1].second == kept("0.2836_lb/in³"));
  CHECK(steel.more.size() == 2 && steel.more[0].second.endsWith(kept("_lb_in²")));
  const PropertiesGroups bare = propertiesGroups(report.bodies[3], imperial);
  CHECK(bare.physical.size() == 3 && bare.physical[0].second == QStringLiteral("No material") &&
        bare.physical[1].second == kept("0.366_in³"));
  CHECK(bare.more.size() == 1);

  const QStringList lines = propertiesCopyText(report, imperial).split(QLatin1Char('\n'));
  CHECK(lines.size() == 6 + 1 + 1 + 3);
  CHECK(lines.value(1) == QStringLiteral("Mass\t0.426 lb"));
  CHECK(lines.value(9) == QStringLiteral("2\tBody2, Body3\tSteel\t0.138 lb\t0.488 in³\t0.7874 × 0.7874 × 0.7874 in"));
  CHECK(lines.value(10) == QStringLiteral("1\tBody4\tNo material\t\t0.366 in³\t0.3937 × 0.7874 × 1.1811 in"));
}

// The design's decimals of masses, areas and volumes (mitcad#3189): with
// 2, 1.23648 kg reads 1.24 kg and 1.2 kg 1.20 kg in the summary, the rows,
// a row's details and Copy alike; without them, the automatic texts.
void decimalsTests() {
  using System = PropertiesSystem;
  CHECK(propertiesMassText(1.23648, System::Metric, 2) == kept("1.24_kg"));
  CHECK(propertiesMassText(1.2, System::Metric, 2) == kept("1.20_kg"));
  CHECK(propertiesMassText(1.23648, System::Metric, 0) == kept("1_kg"));
  CHECK(propertiesMassText(1.23648, System::Metric, 1) == kept("1.2_kg"));
  CHECK(propertiesMassText(1.23648, System::Metric, 3) == kept("1.236_kg"));
  CHECK(propertiesMassText(-0.0001, System::Metric, 2) == kept("0.00_kg"));
  // Rounded in the unit shown: 1.23648 kg is 2.72597 lb.
  CHECK(propertiesMassText(1.23648, System::Imperial, 2) == kept("2.73_lb"));
  CHECK(propertiesMassText(1.23648, PropertiesMassUnit::Grams, 1) == kept("1236.5_g"));
  CHECK(propertiesVolumeText(8000, System::Metric, 2) == kept("8.00_cm³"));
  CHECK(propertiesVolumeText(5400000, System::Metric, 0) == kept("5_dm³"));
  CHECK(propertiesAreaText(2720400, System::Metric, 1) == kept("2.7_m²"));
  // None: the automatic texts, as before.
  CHECK(propertiesMassText(1.23648) == kept("1.236_kg"));

  // Two boxes of 200 cm³: 1.23648 kg and 1.2 kg.
  QJsonArray bodies;
  bodies.append(box(QStringLiteral("F1.b0"), QStringLiteral("Body1"), QStringLiteral("aluminum"), 6.1824, {0, 0, 0},
                    {100, 100, 20}));
  bodies.append(box(QStringLiteral("F2.b0"), QStringLiteral("Body2"), QStringLiteral("steel"), 6.0, {0, 0, 20},
                    {100, 100, 40}));
  const QJsonObject answer{{QStringLiteral("bodies"), bodies},
                           {QStringLiteral("units"), QStringLiteral("metric")},
                           {QStringLiteral("decimals"), 2}};
  const PropertiesReport report = propertiesReport(answer, kNames);
  CHECK(report.decimals == std::optional<int>(2));
  PropertiesUnits units = propertiesUnits(PropertiesUnitChoice::Design, QStringLiteral("mm"), report.designSystem);
  units.decimals = report.decimals;
  CHECK(report.rows.size() == 2);
  const QStringList first = propertiesRowCells(report, 0, units);
  const QStringList second = propertiesRowCells(report, 1, units);
  CHECK(first.value(3) == kept("1.24_kg") && first.value(4) == kept("200.00_cm³"));
  CHECK(second.value(3) == kept("1.20_kg") && second.value(4) == kept("200.00_cm³"));
  const QVector<QPair<QString, QString>> summary = propertiesSummaryValues(report.summary, units);
  CHECK(summary.size() == 5 && summary[1].second == kept("2.44_kg") &&
        summary[2].second == kept("400.00_cm³"));
  // A row's details agree with its row.
  const PropertiesGroups details = propertiesGroups(report.bodies.front(), units);
  CHECK(details.physical ==
        (QVector<QPair<QString, QString>>{
            {QStringLiteral("Material"), QStringLiteral("Aluminum")},
            {QStringLiteral("Density"), kept("6.1824_g/cm³")},
            {QStringLiteral("Mass"), kept("1.24_kg")},
            {QStringLiteral("Volume"), kept("200.00_cm³")},
            {QStringLiteral("Area"), kept("280.00_cm²")},
        }));
  const QStringList lines = propertiesCopyText(report, units).split(QLatin1Char('\n'));
  CHECK(lines.value(1) == QStringLiteral("Mass\t2.44 kg"));
  CHECK(lines.contains(QStringLiteral("1\tBody2\tSteel\t1.20 kg\t200.00 cm³\t100 × 100 × 20 mm")));

  // One body: its summary-less window shows the same text as a row would.
  const QJsonObject one{{QStringLiteral("bodies"), QJsonArray{bodies.at(1)}},
                        {QStringLiteral("units"), QStringLiteral("metric")},
                        {QStringLiteral("decimals"), 2}};
  const PropertiesReport single = propertiesReport(one, kNames);
  PropertiesUnits singleUnits = units;
  singleUnits.decimals = single.decimals;
  CHECK(propertiesGroups(single.bodies.front(), singleUnits).physical.value(2).second == kept("1.20_kg"));
  CHECK(propertiesSummaryValues(single.summary, singleUnits).value(1).second == kept("1.20_kg"));

  // An older design's answer has no decimals: the automatic texts.
  const QJsonObject older{{QStringLiteral("bodies"), bodies}, {QStringLiteral("units"), QStringLiteral("metric")}};
  const PropertiesReport automatic = propertiesReport(older, kNames);
  CHECK(!automatic.decimals.has_value());
  const PropertiesUnits plain =
      propertiesUnits(PropertiesUnitChoice::Design, QStringLiteral("mm"), automatic.designSystem);
  CHECK(propertiesRowCells(automatic, 0, plain).value(3) == kept("1.236_kg"));
  CHECK(propertiesRowCells(automatic, 0, plain).value(4) == kept("200_cm³"));
}

// Mass property overrides (mitcad#5822): a battery's and a motor's
// component overrides stand for their bodies (no material) in the model's
// total, which the summary shows; a steel body's own manual mass says so
// with its calculated one; bodies counted by different overrides stay in
// rows of their own.
void massOverrideTests() {
  QJsonObject battery = box(QStringLiteral("F2.b0"), QStringLiteral("Body1"), QString(), 0.0, {-10, -10, 0},
                            {10, 10, 10});
  battery.insert(QStringLiteral("covered_by"), 0);
  battery.insert(QStringLiteral("counted_mass"), 0.25);
  QJsonObject motor = box(QStringLiteral("F4.b0"), QStringLiteral("Body2"), QString(), 0.0, {90, -10, 0},
                          {110, 10, 10});
  motor.insert(QStringLiteral("covered_by"), 1);
  motor.insert(QStringLiteral("counted_mass"), 0.75);
  QJsonObject servo = box(QStringLiteral("F6.b0"), QStringLiteral("Body3"), QStringLiteral("steel"), 7.85,
                          {0, 0, 0}, {20, 20, 20});
  servo.insert(QStringLiteral("mass"), 0.3);
  servo.insert(QStringLiteral("counted_mass"), 0.3);
  servo.insert(QStringLiteral("calculated"), QJsonObject{{QStringLiteral("mass"), 8000 * 7.85e-6}});
  servo.insert(QStringLiteral("mass_override"),
               QJsonObject{{QStringLiteral("target"),
                            QJsonObject{{QStringLiteral("body"), QStringLiteral("F6.b0")},
                                        {QStringLiteral("name"), QStringLiteral("Body3")}}},
                           {QStringLiteral("stored"), QJsonObject{{QStringLiteral("mass"), 0.3}}},
                           {QStringLiteral("manual"), QJsonArray{QStringLiteral("mass")}}});
  const auto group = [](const QString& name, double mass, double x) {
    return QJsonObject{{QStringLiteral("target"), QJsonObject{{QStringLiteral("name"), name}}},
                       {QStringLiteral("mass"), mass},
                       {QStringLiteral("center_of_mass"), xyz(x, 0, 5)},
                       {QStringLiteral("manual"), QJsonArray{QStringLiteral("mass")}},
                       {QStringLiteral("bodies"), 1}};
  };
  const QJsonObject answer{
      {QStringLiteral("bodies"), QJsonArray{battery, motor, servo}},
      {QStringLiteral("overrides"),
       QJsonArray{group(QStringLiteral("Battery"), 0.25, 0), group(QStringLiteral("Motor"), 0.75, 100)}},
      {QStringLiteral("total"), QJsonObject{{QStringLiteral("mass"), 1.3},
                                            {QStringLiteral("center_of_mass"), xyz(60, 0, 5)},
                                            {QStringLiteral("overridden"), 3}}}};
  const PropertiesReport report = propertiesReport(answer, kNames);
  const PropertiesSummary& s = report.summary;
  // The model's total, each override once; the covered bodies are no
  // bodies without a material.
  CHECK(nearly(s.mass, 1.3));
  CHECK(s.center.has_value() && nearly((*s.center)[0], 60));
  CHECK(s.withoutMaterial == 0);
  CHECK(s.overridden == 3);
  CHECK(s.overrides.size() == 2);
  // Equal blocks counted by different overrides: rows of their own.
  CHECK(report.rows.size() == 3);
  CHECK(report.bodies[0].coveredBy == QStringLiteral("Battery"));
  CHECK(!report.bodies[0].hasMass);
  // The battery is one body: its row shows what it weighs (mitcad#8185).
  CHECK(propertiesRowCells(report, 0, kMm).value(3) == kept("0.250_kg (manual)"));
  CHECK(report.bodies[2].manualMass && report.bodies[2].hasMass);
  CHECK(propertiesRowCells(report, 2, kMm).value(3) == kept("0.300_kg (manual)"));
  const PropertiesGroups servoGroups = propertiesGroups(report.bodies[2], kMm);
  CHECK(servoGroups.physical.contains(qMakePair(QStringLiteral("Mass"), kept("0.300_kg (manual)"))));
  CHECK(servoGroups.physical.contains(qMakePair(QStringLiteral("Calculated mass"), kept("0.063_kg"))));
  const PropertiesGroups batteryGroups = propertiesGroups(report.bodies[0], kMm);
  CHECK(batteryGroups.physical.contains(
      qMakePair(QStringLiteral("Counted in"), QStringLiteral("The manual mass properties of Battery"))));
  const QVector<QPair<QString, QString>> summary = propertiesSummaryValues(s, kMm);
  CHECK(summary.contains(qMakePair(QStringLiteral("Mass"), kept("1.300_kg"))));
  CHECK(summary.contains(qMakePair(QStringLiteral("Manual mass properties"), QStringLiteral("3"))));
  CHECK(summary.contains(qMakePair(QStringLiteral("Mass of Battery"), kept("0.250_kg (manual)"))));
  // In grams (mitcad#7415): manual, calculated and total masses alike.
  PropertiesUnits grams = kMm;
  grams.mass = PropertiesMassUnit::Grams;
  CHECK(propertiesRowCells(report, 2, grams).value(3) == kept("300.000_g (manual)"));
  const PropertiesGroups servoGrams = propertiesGroups(report.bodies[2], grams);
  CHECK(servoGrams.physical.contains(qMakePair(QStringLiteral("Mass"), kept("300.000_g (manual)"))));
  CHECK(servoGrams.physical.contains(qMakePair(QStringLiteral("Calculated mass"), kept("62.800_g"))));
  const QVector<QPair<QString, QString>> summaryGrams = propertiesSummaryValues(s, grams);
  CHECK(summaryGrams.contains(qMakePair(QStringLiteral("Mass"), kept("1300.000_g"))));
  CHECK(summaryGrams.contains(qMakePair(QStringLiteral("Mass of Battery"), kept("250.000_g (manual)"))));
}

// Parts placed several times (mitcad#8185, GitHub #2184): a steel part of
// 8000 mm³ whose component weighs 2 kg by hand is placed twice, and 3 kg were
// entered at a third placement; a pack of two bodies weighs 1 kg by hand. The
// rows and Copy show what each part weighs, as the totals count it, and never
// a share of the pack's mass as a body's.
void placedMassTests() {
  const auto placed = [](const QString& name, const QString& material, double x, int coveredBy, double counted) {
    QJsonObject body = box(QStringLiteral("F2.b0"), name, material, 7.85, {x, 0, 0}, {x + 20, 20, 20});
    body.insert(QStringLiteral("covered_by"), coveredBy);
    body.insert(QStringLiteral("counted_mass"), counted);
    return body;
  };
  const auto group = [](const QString& name, double mass, int bodies) {
    return QJsonObject{{QStringLiteral("target"), QJsonObject{{QStringLiteral("name"), name}}},
                       {QStringLiteral("mass"), mass},
                       {QStringLiteral("center_of_mass"), xyz(7, 0, 5)},
                       {QStringLiteral("manual"), QJsonArray{QStringLiteral("mass"), QStringLiteral("center")}},
                       {QStringLiteral("bodies"), bodies}};
  };
  const QString part = QStringLiteral("Part");
  const QString steel = QStringLiteral("steel");
  const QString pack = QStringLiteral("Pack");
  const QJsonObject answer{
      {QStringLiteral("bodies"),
       QJsonArray{placed(part, steel, 0, 0, 2), placed(part, steel, 50, 1, 2), placed(part, steel, 100, 2, 3),
                  placed(QStringLiteral("Cell"), QString(), 150, 3, 0.5),
                  placed(QStringLiteral("Lid"), QString(), 200, 3, 0.5)}},
      {QStringLiteral("overrides"),
       QJsonArray{group(part, 2, 1), group(part, 2, 1), group(QStringLiteral("Part:3"), 3, 1), group(pack, 1, 2)}},
      {QStringLiteral("total"),
       QJsonObject{{QStringLiteral("mass"), 8}, {QStringLiteral("overridden"), 4}}}};
  const PropertiesReport report = propertiesReport(answer, kNames);
  CHECK(report.rows.size() == 3);
  if (report.rows.size() != 3) {
    return;
  }
  CHECK(propertiesRowCells(report, 0, kMm).value(0) == QStringLiteral("2"));
  CHECK(propertiesRowCells(report, 0, kMm).value(3) == kept("2.000_kg (manual)"));
  CHECK(propertiesRowCells(report, 1, kMm).value(0) == QStringLiteral("1"));
  CHECK(propertiesRowCells(report, 1, kMm).value(3) == kept("3.000_kg (manual)"));
  CHECK(propertiesRowCells(report, 2, kMm).value(3) == QStringLiteral("Counted in Pack"));
  const QString copied = propertiesCopyText(report, kMm);
  // (With plain spaces, for a spreadsheet.)
  for (const QString& text : {QStringLiteral("\t8.000 kg"), QStringLiteral("\t2.000 kg (manual)\t"),
                              QStringLiteral("\t3.000 kg (manual)\t"), QStringLiteral("\tCounted in Pack\t")}) {
    CHECK(copied.contains(text));
  }
  CHECK(!copied.contains(QStringLiteral("0.500 kg")));
  // The part's details have its mass and center, and the calculated mass.
  const PropertiesGroups details = propertiesGroups(report.bodies[0], kMm);
  CHECK(details.physical.contains(qMakePair(QStringLiteral("Mass"), kept("2.000_kg (manual)"))));
  CHECK(details.physical.contains(qMakePair(QStringLiteral("Calculated mass"), kept("0.063_kg"))));
  CHECK(details.place.contains(qMakePair(QStringLiteral("Center of Mass"), kept("(7, 0, 5)_mm (manual)"))));
}

} // namespace

int propertiesReportTests() {
  unitTests();
  massDensityUnitTests();
  tableTests();
  mergeTests();
  oneBodyTests();
  inchCubeTests();
  overrideTests();
  decimalsTests();
  massOverrideTests();
  placedMassTests();
  return failures;
}
MITCAD_UNIT_TEST(propertiesReportTests);
