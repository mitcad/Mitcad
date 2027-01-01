// SPDX-License-Identifier: MIT
#pragma once

// What the Properties window shows (mitcad#1816, app/COMMANDS.md "Physical
// Properties"), read from the model's `properties` answer: each placed
// body by its component's name, its material ("No material" when none is
// set anywhere, without a mass), the summary of several bodies (their
// count, the mass of those with a material, the volume, the center of
// mass weighted by those masses, the box around all), the table's rows
// with equal bodies merged, the even units (kg with three decimals; cm³,
// dm³ or m³; cm² or m²; lengths in the design's unit; or, imperial, lb,
// in³ or ft³, in² or ft², lb/in³ and lb in², mitcad#2905; masses, volumes
// and areas with the design's decimals when it has them, mitcad#3189) and the text
// Copy puts on the clipboard. Masses and densities can be shown in units of
// their own (mitcad#7415). Plain Qt Core, without the model or widgets.

#include <array>
#include <optional>
#include <utility>
#include <vector>

#include <QHash>
#include <QJsonObject>
#include <QPair>
#include <QString>
#include <QStringList>
#include <QVector>

namespace mitcad {

using PropertiesPoint = std::array<double, 3>;

// The unit system the window shows mass, volume, area, density, principal
// moments and the material's values in (mitcad#2905).
enum class PropertiesSystem { Metric, Imperial };

// What the window's Units choice asks for: the design's units, or metric
// or imperial ones whatever the design's are.
enum class PropertiesUnitChoice { Design, Metric, Imperial };

// The units masses and densities (mass per volume) can be shown in, each
// chosen on its own (mitcad#7415), in the order the window lists them.
enum class PropertiesMassUnit { Grams, Kilograms, Ounces, Pounds };
enum class PropertiesDensityUnit {
  GramsPerCubicCentimetre,
  KilogramsPerCubicMetre,
  PoundsPerCubicInch,
  PoundsPerCubicFoot
};
inline constexpr std::array<PropertiesMassUnit, 4> kPropertiesMassUnits{
    PropertiesMassUnit::Grams, PropertiesMassUnit::Kilograms, PropertiesMassUnit::Ounces, PropertiesMassUnit::Pounds};
inline constexpr std::array<PropertiesDensityUnit, 4> kPropertiesDensityUnits{
    PropertiesDensityUnit::GramsPerCubicCentimetre, PropertiesDensityUnit::KilogramsPerCubicMetre,
    PropertiesDensityUnit::PoundsPerCubicInch, PropertiesDensityUnit::PoundsPerCubicFoot};

// A system's own pair: kg and g/cm³, or lb and lb/in³.
PropertiesMassUnit propertiesMassUnit(PropertiesSystem system);
PropertiesDensityUnit propertiesDensityUnit(PropertiesSystem system);
// The units as written after a value: "g", "kg", "oz", "lb"; "g/cm³",
// "kg/m³", "lb/in³", "lb/ft³".
QString propertiesUnitSymbol(PropertiesMassUnit unit);
QString propertiesUnitSymbol(PropertiesDensityUnit unit);
// The model's kg and g/cm³ in a unit, not rounded.
double propertiesMassIn(double kilograms, PropertiesMassUnit unit);
double propertiesDensityIn(double gramsPerCubicCentimetre, PropertiesDensityUnit unit);

// The units the window shows its values in: lengths (coordinates and
// sizes) in `length` ("mm", "in", ...), masses in `mass`, densities in
// `density`, the rest in `system`'s.
struct PropertiesUnits {
  QString length;
  PropertiesSystem system = PropertiesSystem::Metric;
  // The design's decimals of masses, areas and volumes (mitcad#3189);
  // none for the automatic texts.
  std::optional<int> decimals;
  // The system's pair until the window's Mass or Density says otherwise
  // (mitcad#7415).
  PropertiesMassUnit mass = PropertiesMassUnit::Kilograms;
  PropertiesDensityUnit density = PropertiesDensityUnit::GramsPerCubicCentimetre;
  // The values with ordinary spaces, for the clipboard; the window keeps a
  // number and its unit on one line with nonbreaking ones (mitcad#7582).
  bool plainSpaces = false;
};

// The largest number of decimals a design's precision takes (the model's
// MAX_PHYSICAL_DECIMALS).
constexpr int kPropertiesMaxDecimals = 6;

// The units of a choice: the design's length unit and system for Design;
// for Metric or Imperial, the design's length unit when its system is the
// one chosen (a cm design stays in cm), else mm or in. Masses and densities
// are in the pair of the choice's system.
PropertiesUnits propertiesUnits(PropertiesUnitChoice choice, const QString& designLength,
                                PropertiesSystem designSystem);

// The texts below have a nonbreaking space before the unit, inside "kg mm²"
// and around a size's "×" (mitcad#7582, docs/ui/words.md "Values and keys").
//
// The three below take the design's decimals (mitcad#3189): given, the
// number has exactly that many, rounded in the unit shown ("1.20 kg",
// "8.00 cm³"); none, the automatic texts described with each.
//
// A mass with three decimals, in kg ("3.672 kg") or lb ("8.095 lb").
QString propertiesMassText(double kilograms, PropertiesSystem system = PropertiesSystem::Metric,
                           std::optional<int> decimals = std::nullopt);
// The same in a unit of its own ("453.592 g", "16.000 oz"; mitcad#7415).
QString propertiesMassText(double kilograms, PropertiesMassUnit unit, std::optional<int> decimals = std::nullopt);
// A volume with at most three decimals: metric in cm³ below 1 dm³, else
// in dm³ below 1 m³, else in m³ ("8 cm³", "5.4 dm³"); imperial in in³
// below 1 ft³, else in ft³ ("1 in³", "2.5 ft³").
QString propertiesVolumeText(double cubicMillimetres, PropertiesSystem system = PropertiesSystem::Metric,
                             std::optional<int> decimals = std::nullopt);
// An area with at most three decimals: metric in cm² below 1 m², else in
// m² ("24 cm²", "2.72 m²"); imperial in in² below 1 ft², else in ft² ("6
// in²").
QString propertiesAreaText(double squareMillimetres, PropertiesSystem system = PropertiesSystem::Metric,
                           std::optional<int> decimals = std::nullopt);
// A density given in g/cm³: "7.85 g/cm³" with at most four decimals,
// "0.2836 lb/in³" with at most five, "7850 kg/m³" or "490.059 lb/ft³" with at
// most three.
QString propertiesDensityText(double gramsPerCubicCentimetre,
                              PropertiesDensityUnit unit = PropertiesDensityUnit::GramsPerCubicCentimetre);
// Principal moments given in kg mm²: "1, 2, 3 kg mm²" with at most three
// decimals, or in lb in² with at most five.
QString propertiesMomentsText(const PropertiesPoint& kilogramSquareMillimetres,
                              PropertiesSystem system = PropertiesSystem::Metric);
// A box's size in the design's unit: "1800 × 28 × 45 mm".
QString propertiesSizeText(const PropertiesPoint& size, const QString& unit);
// A point in the design's unit: "(10, 20, 5) mm".
QString propertiesPointText(const PropertiesPoint& point, const QString& unit);

// A component's or an occurrence's mass override where it stands for its
// bodies (mitcad#5822): what the user calls it, its mass, center and
// principal moments (none when they could not be had) and how many placed
// bodies it covers.
struct PropertiesOverride {
  QString name;
  double mass = 0.0;
  std::optional<PropertiesPoint> center;
  std::optional<PropertiesPoint> moments;
  bool manualCenter = false;
  bool manualInertia = false;
  int bodies = 0;
};

// One placed body of the answer.
struct PropertiesBody {
  QString uid;
  // The occurrence path by uids ("O1/O4"); empty for the root's bodies.
  QString path;
  // What the window calls it: its component's name, with the body's name
  // when the component has more than one body; the body's name in the
  // root.
  QString name;
  // The log's name, as before (mitcad#1110): "Body1 in Arm:1".
  QString logName;
  // The material's id and the name the window shows; "No material" (and no
  // mass) when none is set anywhere.
  QString materialId;
  QString material;
  bool hasMaterial = false;
  double density = 0.0;
  double mass = 0.0;
  double volume = 0.0;
  double area = 0.0;
  PropertiesPoint center{};
  bool hasBox = false;
  PropertiesPoint min{};
  PropertiesPoint max{};
  PropertiesPoint size{};
  std::optional<PropertiesPoint> moments;
  bool hasCounts = false;
  int faces = 0;
  int edges = 0;
  int vertices = 0;
  // The material's other values (mitcad#1213): its name and text, in the
  // design's system, and in each system for the Units choice (mitcad#2905;
  // the design's where the answer gives no rows of a system).
  QVector<QPair<QString, QString>> materialValues;
  QVector<QPair<QString, QString>> metricMaterialValues;
  QVector<QPair<QString, QString>> imperialMaterialValues;
  // A placed part's definition with its values (equal for equal parts).
  QString part;
  // Mass property overrides (mitcad#5822): whether the body has a mass
  // (its material's or one entered by hand), which of its values were
  // entered by hand (`mass_override`'s `manual`) and which neither were
  // given nor could be estimated (`unavailable`), its calculated mass for
  // comparison, and the component or occurrence whose override counts for
  // it in the totals (`covered_by`).
  bool hasMass = false;
  bool manualMass = false;
  bool manualCenter = false;
  bool manualInertia = false;
  bool centerUnavailable = false;
  bool inertiaUnavailable = false;
  std::optional<double> calculatedMass;
  QString coveredBy;
  // That override, when it stands for this body alone (mitcad#8185): the
  // part's values, which its row and its details show in place of the body's
  // own above. None where it stands for several: no one body has its mass.
  std::optional<PropertiesOverride> cover;
  // The mass the body adds to the total (`counted_mass`): its own, or for
  // a covered body its override's share (all of it on the first one).
  std::optional<double> countedMass;
};

// Several bodies together.
struct PropertiesSummary {
  int count = 0;
  // The mass of the bodies with a material, and how many have none.
  double mass = 0.0;
  int withoutMaterial = 0;
  double volume = 0.0;
  // Weighted by the masses of the bodies with a material; none when no
  // body has one.
  std::optional<PropertiesPoint> center;
  bool hasBox = false;
  PropertiesPoint min{};
  PropertiesPoint max{};
  PropertiesPoint size{};
  // Mass overrides counted (mitcad#5822), and whether one's center could
  // not be had (then there is no center of mass).
  int overridden = 0;
  bool centerUnavailable = false;
  // The components' and occurrences' overrides the totals count, the
  // answer's `overrides`.
  std::vector<PropertiesOverride> overrides;
};

struct PropertiesReport {
  std::vector<PropertiesBody> bodies;
  // The table's rows: the bodies of each (indexes into `bodies`), equal
  // ones in one row, in the order the first of each comes.
  std::vector<std::vector<int>> rows;
  PropertiesSummary summary;
  // The design's unit system, the answer's `units` (mitcad#2905).
  PropertiesSystem designSystem = PropertiesSystem::Metric;
  // The design's decimals of masses, areas and volumes, the answer's
  // `decimals` (mitcad#3189); none for the automatic texts.
  std::optional<int> decimals;
  // The design's Thousands separator of property values, the answer's
  // `thousands_separator` (mitcad#4791).
  bool thousandsSeparator = false;
};

// The report of the model's `properties` answer; `materialNames` gives a
// built-in material's name as the language shows it by its id. Another
// material has the answer's `material_name` as it is, the name the user gave
// (mitcad#8208), and its id only where the answer has none.
PropertiesReport propertiesReport(const QJsonObject& answer, const QHash<QString, QString>& materialNames);

// Whether two bodies count as one part in the table: the same material
// (or both none) and the same volume, and either the same body in another
// occurrence, the same placed part (`part`) or the same size along the
// design's axes, within 1e-6 mm; parts whose masses were entered by hand
// only with the same mass, and bodies counted in one override with others
// only by the same override (mitcad#5822, mitcad#8185).
bool propertiesEqual(const PropertiesBody& a, const PropertiesBody& b);

// The table's column headings and a row's cells: quantity, name,
// material, mass (of each, as the totals count it: the manual one of the
// body or of the component it is; for a body of a component with several,
// what it is counted in; empty without a material), volume and size.
QStringList propertiesHeadings();
QStringList propertiesRowCells(const PropertiesReport& report, int row, const PropertiesUnits& units);

// The summary's labels and values, in order: Bodies, Mass (and Without
// material when some have none), Volume, Center of Mass (when known) and
// Bounding Box.
QVector<QPair<QString, QString>> propertiesSummaryValues(const PropertiesSummary& summary,
                                                         const PropertiesUnits& units);

// A body's values in the window's three groups.
struct PropertiesGroups {
  QVector<QPair<QString, QString>> physical;
  QVector<QPair<QString, QString>> place;
  QVector<QPair<QString, QString>> more;
};
PropertiesGroups propertiesGroups(const PropertiesBody& body, const PropertiesUnits& units);

// What Copy puts on the clipboard, tab-separated lines joined by "\n":
// several bodies' summary (label, value), an empty line and the table with
// its headings; one body's groups' rows. Its spaces are ordinary ones.
QString propertiesCopyText(const PropertiesReport& report, const PropertiesUnits& units);

// A text for the log: "×" as "x", "³" as "3", "²" as "2", ordinary spaces.
QString propertiesLogText(QString text);

} // namespace mitcad
