// SPDX-License-Identifier: MIT
#include "PropertiesReport.hpp"

#include <algorithm>
#include <cmath>
#include <cstddef>

#include <QJsonArray>
#include <QJsonValue>
#include <QObject>
#include <QRegularExpression>

#include "../framework/LengthUnits.hpp"

namespace mitcad {

namespace {

// Lengths compare within 1e-6 mm; volumes within a millionth of their size.
constexpr double kLengthTolerance = 1e-6;
constexpr double kVolumeTolerance = 1e-6;

// The imperial units (mitcad#2905): the international pound and inch.
constexpr double kKilogramsPerPound = 0.45359237;
constexpr double kSquareMillimetresPerSquareInch = 25.4 * 25.4;
constexpr double kSquareMillimetresPerSquareFoot = 144.0 * kSquareMillimetresPerSquareInch;
constexpr double kCubicMillimetresPerCubicInch = 25.4 * 25.4 * 25.4;
constexpr double kCubicMillimetresPerCubicFoot = 1728.0 * kCubicMillimetresPerCubicInch;
// g/cm³ in a lb/in³: 453.59237 g over 16.387064 cm³.
constexpr double kGramsPerCubicCentimetreInPoundsPerCubicInch = 453.59237 / 16.387064;

// The model's text of a material's value with each number kept beside its
// unit; a curve's words ("250 MPa at a strain of 0.002 to 360 MPa at 0.05")
// keep their spaces.
QString unitsKept(QString text) {
  static const QRegularExpression beforeUnit(QStringLiteral("([0-9]) (?!(?:at|to) )"));
  return text.replace(beforeUnit, QStringLiteral("\\1\u00a0"));
}

// A material's rows of the answer: their names and texts.
QVector<QPair<QString, QString>> materialRows(const QJsonValue& rows) {
  QVector<QPair<QString, QString>> values;
  for (const QJsonValue& row : rows.toArray()) {
    const QJsonObject property = row.toObject();
    values.append(qMakePair(property.value(QStringLiteral("name")).toString(),
                            unitsKept(property.value(QStringLiteral("text")).toString())));
  }
  return values;
}

PropertiesPoint pointOf(const QJsonValue& value) {
  const QJsonArray a = value.toArray();
  return {a.at(0).toDouble(), a.at(1).toDouble(), a.at(2).toDouble()};
}

bool hasPoint(const QJsonValue& value) { return value.toArray().size() == 3; }

QString unitOf(const QString& unit) { return unit.isEmpty() ? QStringLiteral("mm") : unit; }

bool sameSize(const PropertiesPoint& a, const PropertiesPoint& b) {
  for (std::size_t i = 0; i < 3; ++i) {
    if (std::abs(a[i] - b[i]) > kLengthTolerance) {
      return false;
    }
  }
  return true;
}

using Values = QVector<QPair<QString, QString>>;

void add(Values& values, const QString& label, const QString& value) { values.append(qMakePair(label, value)); }

// A number with exactly `decimals` decimals, rounded; never "-0.00".
QString fixedText(double value, int decimals) {
  QString text = QString::number(value, 'f', std::max(0, decimals));
  if (text.startsWith(QLatin1Char('-'))) {
    bool zero = true;
    for (const QChar c : text.mid(1)) {
      zero = zero && (c == QLatin1Char('0') || c == QLatin1Char('.'));
    }
    if (zero) {
      text.remove(0, 1);
    }
  }
  return text;
}

// A volume's or an area's number: with the design's decimals when it has
// them (mitcad#3189), else with at most three.
QString quantityText(double value, std::optional<int> decimals) {
  return decimals ? fixedText(value, *decimals) : plainDecimal(value, 3);
}

// A value's text as `units` wants its spaces (PropertiesUnits::plainSpaces).
QString spaced(const QString& text, const PropertiesUnits& units) {
  return units.plainSpaces ? withPlainSpaces(text) : text;
}

// Whether two masses entered by hand are the same.
bool sameMass(double a, double b) { return std::abs(a - b) <= 1e-12 * std::max(1.0, std::abs(a)); }

// The mass entered by hand that is a part's own weight: of the component the
// body is, before the body's (mitcad#8185).
std::optional<double> manualPartMass(const PropertiesBody& body) {
  if (body.cover) {
    return body.cover->mass;
  }
  return body.manualMass ? std::optional<double>(body.mass) : std::nullopt;
}

// What a body is counted in with others; empty for one that is a part.
QString countedWithOthers(const PropertiesBody& body) { return body.cover ? QString() : body.coveredBy; }

// A value entered by hand says so (mitcad#5822): "0.250 kg (manual)".
QString manualText(const QString& text, bool manual) {
  return manual ? QObject::tr("%1 (manual)").arg(text) : text;
}

} // namespace

PropertiesMassUnit propertiesMassUnit(PropertiesSystem system) {
  return system == PropertiesSystem::Imperial ? PropertiesMassUnit::Pounds : PropertiesMassUnit::Kilograms;
}

PropertiesDensityUnit propertiesDensityUnit(PropertiesSystem system) {
  return system == PropertiesSystem::Imperial ? PropertiesDensityUnit::PoundsPerCubicInch
                                              : PropertiesDensityUnit::GramsPerCubicCentimetre;
}

QString propertiesUnitSymbol(PropertiesMassUnit unit) {
  switch (unit) {
  case PropertiesMassUnit::Grams:
    return QStringLiteral("g");
  case PropertiesMassUnit::Kilograms:
    return QStringLiteral("kg");
  case PropertiesMassUnit::Ounces:
    return QStringLiteral("oz");
  case PropertiesMassUnit::Pounds:
    return QStringLiteral("lb");
  }
  return QStringLiteral("kg");
}

QString propertiesUnitSymbol(PropertiesDensityUnit unit) {
  switch (unit) {
  case PropertiesDensityUnit::GramsPerCubicCentimetre:
    return QStringLiteral("g/cm³");
  case PropertiesDensityUnit::KilogramsPerCubicMetre:
    return QStringLiteral("kg/m³");
  case PropertiesDensityUnit::PoundsPerCubicInch:
    return QStringLiteral("lb/in³");
  case PropertiesDensityUnit::PoundsPerCubicFoot:
    return QStringLiteral("lb/ft³");
  }
  return QStringLiteral("g/cm³");
}

double propertiesMassIn(double kilograms, PropertiesMassUnit unit) {
  switch (unit) {
  case PropertiesMassUnit::Grams:
    return kilograms * 1000.0;
  case PropertiesMassUnit::Kilograms:
    return kilograms;
  case PropertiesMassUnit::Ounces:
    return kilograms / kKilogramsPerPound * 16.0;
  case PropertiesMassUnit::Pounds:
    return kilograms / kKilogramsPerPound;
  }
  return kilograms;
}

double propertiesDensityIn(double gramsPerCubicCentimetre, PropertiesDensityUnit unit) {
  switch (unit) {
  case PropertiesDensityUnit::GramsPerCubicCentimetre:
    return gramsPerCubicCentimetre;
  case PropertiesDensityUnit::KilogramsPerCubicMetre:
    return gramsPerCubicCentimetre * 1000.0;
  case PropertiesDensityUnit::PoundsPerCubicInch:
    return gramsPerCubicCentimetre / kGramsPerCubicCentimetreInPoundsPerCubicInch;
  case PropertiesDensityUnit::PoundsPerCubicFoot:
    return gramsPerCubicCentimetre / kGramsPerCubicCentimetreInPoundsPerCubicInch * 1728.0;
  }
  return gramsPerCubicCentimetre;
}

PropertiesUnits propertiesUnits(PropertiesUnitChoice choice, const QString& designLength,
                                PropertiesSystem designSystem) {
  const QString length = unitOf(designLength);
  const auto units = [](const QString& shownLength, PropertiesSystem system) {
    return PropertiesUnits{shownLength, system, std::nullopt, propertiesMassUnit(system),
                           propertiesDensityUnit(system)};
  };
  switch (choice) {
  case PropertiesUnitChoice::Design:
    return units(length, designSystem);
  case PropertiesUnitChoice::Metric:
    return units(designSystem == PropertiesSystem::Metric ? length : QStringLiteral("mm"), PropertiesSystem::Metric);
  case PropertiesUnitChoice::Imperial:
    return units(designSystem == PropertiesSystem::Imperial ? length : QStringLiteral("in"),
                 PropertiesSystem::Imperial);
  }
  return units(length, designSystem);
}

QString propertiesMassText(double kilograms, PropertiesMassUnit unit, std::optional<int> decimals) {
  return fixedText(propertiesMassIn(kilograms, unit), decimals.value_or(3)) + kNoBreakSpace +
         propertiesUnitSymbol(unit);
}

QString propertiesMassText(double kilograms, PropertiesSystem system, std::optional<int> decimals) {
  return propertiesMassText(kilograms, propertiesMassUnit(system), decimals);
}

QString propertiesDensityText(double gramsPerCubicCentimetre, PropertiesDensityUnit unit) {
  int decimals = 3;
  if (unit == PropertiesDensityUnit::GramsPerCubicCentimetre) {
    decimals = 4;
  } else if (unit == PropertiesDensityUnit::PoundsPerCubicInch) {
    decimals = 5;
  }
  return plainDecimal(propertiesDensityIn(gramsPerCubicCentimetre, unit), decimals) + kNoBreakSpace +
         propertiesUnitSymbol(unit);
}

QString propertiesMomentsText(const PropertiesPoint& kilogramSquareMillimetres, PropertiesSystem system) {
  if (system == PropertiesSystem::Imperial) {
    const double scale = 1.0 / (kKilogramsPerPound * kSquareMillimetresPerSquareInch);
    const PropertiesPoint& m = kilogramSquareMillimetres;
    return QStringLiteral("%1, %2, %3\u00a0lb\u00a0in²")
        .arg(plainDecimal(m[0] * scale, 5), plainDecimal(m[1] * scale, 5), plainDecimal(m[2] * scale, 5));
  }
  const PropertiesPoint& m = kilogramSquareMillimetres;
  return QStringLiteral("%1, %2, %3\u00a0kg\u00a0mm²")
      .arg(plainDecimal(m[0], 3), plainDecimal(m[1], 3), plainDecimal(m[2], 3));
}

QString propertiesVolumeText(double cubicMillimetres, PropertiesSystem system, std::optional<int> decimals) {
  const double size = std::abs(cubicMillimetres);
  if (system == PropertiesSystem::Imperial) {
    if (size >= kCubicMillimetresPerCubicFoot) {
      return quantityText(cubicMillimetres / kCubicMillimetresPerCubicFoot, decimals) + QStringLiteral("\u00a0ft³");
    }
    return quantityText(cubicMillimetres / kCubicMillimetresPerCubicInch, decimals) + QStringLiteral("\u00a0in³");
  }
  if (size >= 1e9) {
    return quantityText(cubicMillimetres / 1e9, decimals) + QStringLiteral("\u00a0m³");
  }
  if (size >= 1e6) {
    return quantityText(cubicMillimetres / 1e6, decimals) + QStringLiteral("\u00a0dm³");
  }
  return quantityText(cubicMillimetres / 1e3, decimals) + QStringLiteral("\u00a0cm³");
}

QString propertiesAreaText(double squareMillimetres, PropertiesSystem system, std::optional<int> decimals) {
  if (system == PropertiesSystem::Imperial) {
    if (std::abs(squareMillimetres) >= kSquareMillimetresPerSquareFoot) {
      return quantityText(squareMillimetres / kSquareMillimetresPerSquareFoot, decimals) + QStringLiteral("\u00a0ft²");
    }
    return quantityText(squareMillimetres / kSquareMillimetresPerSquareInch, decimals) + QStringLiteral("\u00a0in²");
  }
  if (std::abs(squareMillimetres) >= 1e6) {
    return quantityText(squareMillimetres / 1e6, decimals) + QStringLiteral("\u00a0m²");
  }
  return quantityText(squareMillimetres / 1e2, decimals) + QStringLiteral("\u00a0cm²");
}

QString propertiesSizeText(const PropertiesPoint& size, const QString& unit) {
  return QStringLiteral("%1\u00a0×\u00a0%2\u00a0×\u00a0%3\u00a0%4")
      .arg(coordinateInUnit(size[0], unit), coordinateInUnit(size[1], unit), coordinateInUnit(size[2], unit),
           unitOf(unit));
}

QString propertiesPointText(const PropertiesPoint& point, const QString& unit) {
  return QStringLiteral("(%1, %2, %3)\u00a0%4")
      .arg(coordinateInUnit(point[0], unit), coordinateInUnit(point[1], unit), coordinateInUnit(point[2], unit),
           unitOf(unit));
}

PropertiesReport propertiesReport(const QJsonObject& answer, const QHash<QString, QString>& materialNames) {
  PropertiesReport report;
  report.designSystem = answer.value(QStringLiteral("units")).toString() == QStringLiteral("imperial")
                            ? PropertiesSystem::Imperial
                            : PropertiesSystem::Metric;
  // The design's decimals of masses, areas and volumes (mitcad#3189).
  const QJsonValue decimals = answer.value(QStringLiteral("decimals"));
  if (decimals.isDouble()) {
    report.decimals = std::clamp(decimals.toInt(), 0, kPropertiesMaxDecimals);
  }
  // Its Thousands separator of property values (mitcad#4791).
  report.thousandsSeparator = answer.value(QStringLiteral("thousands_separator")).toBool();
  // The components' and occurrences' mass overrides the totals count
  // (mitcad#5822).
  for (const QJsonValue& value : answer.value(QStringLiteral("overrides")).toArray()) {
    const QJsonObject entry = value.toObject();
    PropertiesOverride shown;
    shown.name = entry.value(QStringLiteral("target")).toObject().value(QStringLiteral("name")).toString();
    shown.mass = entry.value(QStringLiteral("mass")).toDouble();
    if (hasPoint(entry.value(QStringLiteral("center_of_mass")))) {
      shown.center = pointOf(entry.value(QStringLiteral("center_of_mass")));
    }
    if (hasPoint(entry.value(QStringLiteral("principal_moments")))) {
      shown.moments = pointOf(entry.value(QStringLiteral("principal_moments")));
    }
    const QJsonArray manual = entry.value(QStringLiteral("manual")).toArray();
    shown.manualCenter = manual.contains(QStringLiteral("center"));
    shown.manualInertia = manual.contains(QStringLiteral("inertia"));
    shown.bodies = entry.value(QStringLiteral("bodies")).toInt();
    report.summary.overrides.push_back(shown);
  }
  for (const QJsonValue& value : answer.value(QStringLiteral("bodies")).toArray()) {
    const QJsonObject entry = value.toObject();
    PropertiesBody body;
    body.uid = entry.value(QStringLiteral("uid")).toString();
    body.path = entry.value(QStringLiteral("path")).toString();
    const QString bodyName = entry.value(QStringLiteral("name")).toString();
    const QString occurrence = entry.value(QStringLiteral("occurrence")).toString();
    body.logName = occurrence.isEmpty() ? bodyName : QStringLiteral("%1 in %2").arg(bodyName, occurrence);
    // Its component's own name, never the occurrence path; the body's name
    // too where the component has others.
    const QString component = entry.value(QStringLiteral("component_name")).toString();
    if (component.isEmpty()) {
      body.name = bodyName;
    } else if (entry.value(QStringLiteral("component_bodies")).toInt(1) > 1) {
      body.name = QObject::tr("%1 (%2)").arg(component, bodyName);
    } else {
      body.name = component;
    }
    // No material set anywhere: said in words, without a mass (the model's
    // built-in default only stands in for agents).
    body.materialId = entry.value(QStringLiteral("material")).toString();
    body.hasMaterial = !entry.value(QStringLiteral("no_material")).toBool() && !body.materialId.isEmpty();
    if (body.hasMaterial) {
      // A built-in one as the language shows it, another by the name the user
      // gave it (mitcad#8208).
      body.material = materialNames.value(
          body.materialId, entry.value(QStringLiteral("material_name")).toString(body.materialId));
    } else {
      body.materialId.clear();
      body.material = QObject::tr("No material");
    }
    body.density = entry.value(QStringLiteral("density")).toDouble();
    // Mass properties entered by hand (mitcad#5822): a mass also without a
    // material.
    const QJsonObject manual = entry.value(QStringLiteral("mass_override")).toObject();
    const QJsonArray manualValues = manual.value(QStringLiteral("manual")).toArray();
    const QJsonArray unavailable = manual.value(QStringLiteral("unavailable")).toArray();
    body.manualMass = manualValues.contains(QStringLiteral("mass"));
    body.manualCenter = manualValues.contains(QStringLiteral("center"));
    body.manualInertia = manualValues.contains(QStringLiteral("inertia"));
    body.centerUnavailable = unavailable.contains(QStringLiteral("center"));
    body.inertiaUnavailable = unavailable.contains(QStringLiteral("inertia"));
    const QJsonValue calculated = entry.value(QStringLiteral("calculated")).toObject().value(QStringLiteral("mass"));
    if (body.manualMass && calculated.isDouble()) {
      body.calculatedMass = calculated.toDouble();
    }
    const QJsonValue coveredBy = entry.value(QStringLiteral("covered_by"));
    if (coveredBy.isDouble()) {
      const int index = coveredBy.toInt();
      if (index >= 0 && index < static_cast<int>(report.summary.overrides.size())) {
        const PropertiesOverride& covering = report.summary.overrides[static_cast<std::size_t>(index)];
        body.coveredBy = covering.name;
        if (covering.bodies == 1) {
          body.cover = covering;
        }
      }
    }
    const QJsonValue counted = entry.value(QStringLiteral("counted_mass"));
    if (counted.isDouble()) {
      body.countedMass = counted.toDouble();
    }
    body.hasMass = (body.hasMaterial || body.manualMass) && entry.value(QStringLiteral("mass")).isDouble();
    body.mass = body.hasMass ? entry.value(QStringLiteral("mass")).toDouble() : 0.0;
    body.volume = entry.value(QStringLiteral("volume")).toDouble();
    body.area = entry.value(QStringLiteral("area")).toDouble();
    body.center = pointOf(entry.value(QStringLiteral("center_of_mass")));
    const QJsonObject box = entry.value(QStringLiteral("bbox")).toObject();
    if (hasPoint(box.value(QStringLiteral("min"))) && hasPoint(box.value(QStringLiteral("max")))) {
      body.hasBox = true;
      body.min = pointOf(box.value(QStringLiteral("min")));
      body.max = pointOf(box.value(QStringLiteral("max")));
      for (std::size_t i = 0; i < 3; ++i) {
        body.size[i] = body.max[i] - body.min[i];
      }
    }
    if (hasPoint(entry.value(QStringLiteral("principal_moments")))) {
      body.moments = pointOf(entry.value(QStringLiteral("principal_moments")));
    }
    if (entry.contains(QStringLiteral("faces"))) {
      body.hasCounts = true;
      body.faces = entry.value(QStringLiteral("faces")).toInt();
      body.edges = entry.value(QStringLiteral("edges")).toInt();
      body.vertices = entry.value(QStringLiteral("vertices")).toInt();
    }
    if (body.hasMaterial) {
      body.materialValues = materialRows(entry.value(QStringLiteral("material_properties")));
      // Each system's rows for the Units choice (mitcad#2905); the
      // design's where a system's are not given.
      const QJsonObject byUnits = entry.value(QStringLiteral("material_properties_by_units")).toObject();
      body.metricMaterialValues = byUnits.contains(QStringLiteral("metric"))
                                      ? materialRows(byUnits.value(QStringLiteral("metric")))
                                      : body.materialValues;
      body.imperialMaterialValues = byUnits.contains(QStringLiteral("imperial"))
                                        ? materialRows(byUnits.value(QStringLiteral("imperial")))
                                        : body.materialValues;
    }
    body.part = entry.value(QStringLiteral("part")).toString();
    report.bodies.push_back(std::move(body));
  }

  // The rows: each body joins the first row whose first body it equals.
  for (int i = 0; i < static_cast<int>(report.bodies.size()); ++i) {
    bool joined = false;
    for (std::vector<int>& row : report.rows) {
      if (propertiesEqual(report.bodies[static_cast<std::size_t>(row.front())],
                          report.bodies[static_cast<std::size_t>(i)])) {
        row.push_back(i);
        joined = true;
        break;
      }
    }
    if (!joined) {
      report.rows.push_back({i});
    }
  }

  PropertiesSummary& summary = report.summary;
  summary.count = static_cast<int>(report.bodies.size());
  PropertiesPoint weighted{};
  for (const PropertiesBody& body : report.bodies) {
    summary.volume += body.volume;
    if (!body.coveredBy.isEmpty()) {
      // Counted by its component's or occurrence's override (mitcad#5822).
    } else if (body.hasMass) {
      summary.mass += body.mass;
      for (std::size_t i = 0; i < 3; ++i) {
        weighted[i] += body.mass * body.center[i];
      }
    } else {
      ++summary.withoutMaterial;
    }
    if (body.hasBox) {
      for (std::size_t i = 0; i < 3; ++i) {
        summary.min[i] = summary.hasBox ? std::min(summary.min[i], body.min[i]) : body.min[i];
        summary.max[i] = summary.hasBox ? std::max(summary.max[i], body.max[i]) : body.max[i];
      }
      summary.hasBox = true;
    }
  }
  if (summary.mass > 0.0) {
    summary.center = PropertiesPoint{weighted[0] / summary.mass, weighted[1] / summary.mass,
                                     weighted[2] / summary.mass};
  }
  // The model's total where it gives one (mitcad#5822): the mass overrides
  // resolved there, each component's or occurrence's once; with bodies
  // without a material, the mass and center of what has a mass.
  const QJsonObject total = answer.value(QStringLiteral("total")).toObject();
  const QString massKey = total.value(QStringLiteral("mass")).isDouble() ? QStringLiteral("mass")
                                                                          : QStringLiteral("known_mass");
  if (total.value(massKey).isDouble()) {
    summary.mass = total.value(massKey).toDouble();
    const QJsonValue center = total.value(massKey == QStringLiteral("mass") ? QStringLiteral("center_of_mass")
                                                                           : QStringLiteral("known_center_of_mass"));
    summary.center = hasPoint(center) ? std::optional<PropertiesPoint>(pointOf(center)) : std::nullopt;
  }
  summary.overridden = total.value(QStringLiteral("overridden")).toInt();
  summary.centerUnavailable =
      total.value(QStringLiteral("unavailable")).toArray().contains(QStringLiteral("center"));
  if (summary.centerUnavailable) {
    summary.center.reset();
  }
  for (std::size_t i = 0; i < 3; ++i) {
    summary.size[i] = summary.max[i] - summary.min[i];
  }
  return report;
}

bool propertiesEqual(const PropertiesBody& a, const PropertiesBody& b) {
  if (a.hasMaterial != b.hasMaterial || a.materialId != b.materialId) {
    return false;
  }
  // Masses entered by hand (mitcad#5822): parts of unequal ones stay apart,
  // and so do bodies counted with others by different overrides.
  const std::optional<double> massA = manualPartMass(a);
  const std::optional<double> massB = manualPartMass(b);
  if (countedWithOthers(a) != countedWithOthers(b) || massA.has_value() != massB.has_value()) {
    return false;
  }
  if (massA && !sameMass(*massA, *massB)) {
    return false;
  }
  if (std::abs(a.volume - b.volume) > kVolumeTolerance * std::max(1.0, std::abs(a.volume))) {
    return false;
  }
  if (a.uid == b.uid || (!a.part.isEmpty() && a.part == b.part)) {
    return true;
  }
  return a.hasBox && b.hasBox && sameSize(a.size, b.size);
}

QStringList propertiesHeadings() {
  return {QObject::tr("Quantity"), QObject::tr("Name"), QObject::tr("Material"), QObject::tr("Mass"),
          QObject::tr("Volume"), QObject::tr("Size")};
}

QStringList propertiesRowCells(const PropertiesReport& report, int row, const PropertiesUnits& units) {
  const std::vector<int>& members = report.rows.at(static_cast<std::size_t>(row));
  const PropertiesBody& first = report.bodies.at(static_cast<std::size_t>(members.front()));
  // Bodies merged by their size and volume may have other names: each once.
  QStringList names;
  for (const int i : members) {
    const QString& name = report.bodies.at(static_cast<std::size_t>(i)).name;
    if (!names.contains(name)) {
      names << name;
    }
  }
  // What one of them weighs as a part: never its share of an override that
  // stands for several bodies (mitcad#8185).
  QString mass;
  if (const QString with = countedWithOthers(first); !with.isEmpty()) {
    mass = QObject::tr("Counted in %1").arg(with);
  } else if (const std::optional<double> manual = manualPartMass(first)) {
    mass = manualText(spaced(propertiesMassText(*manual, units.mass, units.decimals), units), true);
  } else if (first.hasMass) {
    mass = spaced(propertiesMassText(first.mass, units.mass, units.decimals), units);
  }
  return {QString::number(static_cast<int>(members.size())), names.join(QStringLiteral(", ")), first.material, mass,
          spaced(propertiesVolumeText(first.volume, units.system, units.decimals), units),
          first.hasBox ? spaced(propertiesSizeText(first.size, units.length), units) : QString()};
}

QVector<QPair<QString, QString>> propertiesSummaryValues(const PropertiesSummary& summary,
                                                         const PropertiesUnits& units) {
  Values values;
  add(values, QObject::tr("Bodies"), QString::number(summary.count));
  add(values, QObject::tr("Mass"), spaced(propertiesMassText(summary.mass, units.mass, units.decimals), units));
  if (summary.withoutMaterial > 0) {
    add(values, QObject::tr("Bodies without material"), QString::number(summary.withoutMaterial));
  }
  // Mass properties entered by hand (mitcad#5822): how many count.
  if (summary.overridden > 0) {
    add(values, QObject::tr("Manual mass properties"), QString::number(summary.overridden));
  }
  // Each component's or occurrence's, which stands for its bodies once.
  for (const PropertiesOverride& shown : summary.overrides) {
    add(values, QObject::tr("Mass of %1").arg(shown.name),
        manualText(spaced(propertiesMassText(shown.mass, units.mass, units.decimals), units), true));
  }
  add(values, QObject::tr("Volume"),
      spaced(propertiesVolumeText(summary.volume, units.system, units.decimals), units));
  if (summary.center) {
    add(values, QObject::tr("Center of Mass"), spaced(propertiesPointText(*summary.center, units.length), units));
  } else if (summary.centerUnavailable) {
    add(values, QObject::tr("Center of Mass"), QObject::tr("Unavailable: a manual mass has no center to go by"));
  }
  if (summary.hasBox) {
    add(values, QObject::tr("Bounding Box"), spaced(propertiesSizeText(summary.size, units.length), units));
  }
  return values;
}

PropertiesGroups propertiesGroups(const PropertiesBody& body, const PropertiesUnits& units) {
  PropertiesGroups groups;
  add(groups.physical, QObject::tr("Material"), body.material);
  if (body.hasMaterial) {
    add(groups.physical, QObject::tr("Density"), spaced(propertiesDensityText(body.density, units.density), units));
    for (const auto& [name, value] :
         units.system == PropertiesSystem::Imperial ? body.imperialMaterialValues : body.metricMaterialValues) {
      add(groups.physical, name, spaced(value, units));
    }
  }
  // A mass entered by hand says so, with the calculated one beside it
  // (mitcad#5822); that of the component the body is before the body's own
  // (mitcad#8185).
  const std::optional<double> manual = manualPartMass(body);
  if (manual || body.hasMass) {
    add(groups.physical, QObject::tr("Mass"),
        manualText(spaced(propertiesMassText(manual.value_or(body.mass), units.mass, units.decimals), units),
                   manual.has_value()));
  }
  const std::optional<double> calculated =
      body.cover && body.hasMass && !body.manualMass ? std::optional<double>(body.mass) : body.calculatedMass;
  if (calculated) {
    add(groups.physical, QObject::tr("Calculated mass"),
        spaced(propertiesMassText(*calculated, units.mass, units.decimals), units));
  }
  if (!body.coveredBy.isEmpty()) {
    add(groups.physical, QObject::tr("Counted in"), QObject::tr("The manual mass properties of %1").arg(body.coveredBy));
  }
  add(groups.physical, QObject::tr("Volume"),
      spaced(propertiesVolumeText(body.volume, units.system, units.decimals), units));
  add(groups.physical, QObject::tr("Area"),
      spaced(propertiesAreaText(body.area, units.system, units.decimals), units));
  // The center of the body's volume where no material gives it a mass:
  // the same point for any one density.
  if (body.cover ? !body.cover->center : body.centerUnavailable) {
    add(groups.place, QObject::tr("Center of Mass"), QObject::tr("Unavailable: a manual mass has no center to go by"));
  } else {
    const PropertiesPoint center = body.cover ? *body.cover->center : body.center;
    add(groups.place, QObject::tr("Center of Mass"),
        manualText(spaced(propertiesPointText(center, units.length), units),
                   body.cover ? body.cover->manualCenter : body.manualCenter));
  }
  if (body.hasBox) {
    add(groups.place, QObject::tr("Bounding Box"), spaced(propertiesSizeText(body.size, units.length), units));
  }
  const std::optional<PropertiesPoint> moments =
      body.cover                                        ? body.cover->moments
      : body.hasMass && !body.inertiaUnavailable ? body.moments
                                                        : std::nullopt;
  if (moments) {
    add(groups.more, QObject::tr("Principal Moments"),
        manualText(spaced(propertiesMomentsText(*moments, units.system), units),
                   body.cover ? body.cover->manualInertia : body.manualInertia));
  }
  if (body.hasCounts) {
    add(groups.more, QObject::tr("Faces / Edges / Vertices"),
        QStringLiteral("%1 / %2 / %3").arg(body.faces).arg(body.edges).arg(body.vertices));
  }
  return groups;
}

QString propertiesCopyText(const PropertiesReport& report, const PropertiesUnits& shown) {
  PropertiesUnits units = shown;
  units.plainSpaces = true;
  QStringList lines;
  const auto pairs = [&lines](const Values& values) {
    for (const auto& [label, value] : values) {
      lines << label + QLatin1Char('\t') + value;
    }
  };
  if (report.bodies.size() == 1) {
    const PropertiesGroups groups = propertiesGroups(report.bodies.front(), units);
    lines << report.bodies.front().name;
    pairs(groups.physical);
    pairs(groups.place);
    pairs(groups.more);
    return lines.join(QLatin1Char('\n'));
  }
  pairs(propertiesSummaryValues(report.summary, units));
  lines << QString();
  lines << propertiesHeadings().join(QLatin1Char('\t'));
  for (int row = 0; row < static_cast<int>(report.rows.size()); ++row) {
    lines << propertiesRowCells(report, row, units).join(QLatin1Char('\t'));
  }
  return lines.join(QLatin1Char('\n'));
}

QString propertiesLogText(QString text) {
  return withPlainSpaces(text.replace(QChar(0x00D7), QLatin1Char('x')).replace(QChar(0x00B3), QLatin1Char('3'))
                             .replace(QChar(0x00B2), QLatin1Char('2')));
}

} // namespace mitcad
