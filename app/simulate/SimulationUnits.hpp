// SPDX-License-Identifier: MIT
// The Simulate workspace's units (mitcad#1335 section 14, mitcad#3283, mitcad#3332;
// app/COMMANDS.md "The Simulate workspace"): the model keeps a study's values in
// millimetres, newtons and megapascals, and its heat in °C, W/m², W/m³ and
// W/(m²·K); the panels and the results show them in the design's unit
// system: a metric design N, MPa, N·mm, mm/s², lengths in mm and the heat in
// the model's units, an inch design (in, ft, mil, yd) lbf, psi, lbf·in,
// in/s², lengths in inches, °F, BTU/(h·ft²), BTU/(h·ft³), BTU/(h·ft²·°F)
// and BTU/(h·ft·°F). Plain Qt Core.
#pragma once

#include <functional>

#include <QString>

#include "SimulationResults.hpp"

namespace mitcad::simulate {

// A shown unit: its name, its size in the model's unit of the same
// quantity (1 lbf is 4.448… N) and, for a temperature scale, where the
// model's zero lies on it (0 °C is 32 °F).
struct QuantityUnit {
  QString name;
  double size = 1.0;
  double offset = 0.0;
};

struct Units {
  bool imperial = false;
  QuantityUnit length;       // mm or in
  QuantityUnit force;        // N or lbf
  QuantityUnit stress;       // MPa or psi
  QuantityUnit moment;       // N·mm or lbf·in
  QuantityUnit acceleration; // mm/s² or in/s²
  // Heat (mitcad#3332).
  QuantityUnit temperature;    // °C or °F
  QuantityUnit heatFlux;       // W/m² or BTU/(h·ft²)
  QuantityUnit heatGeneration; // W/m³ or BTU/(h·ft³)
  QuantityUnit convection;     // W/(m²·K) or BTU/(h·ft²·°F)
  QuantityUnit conductivity;   // W/(m·K) or BTU/(h·ft·°F)
  QuantityUnit heat;           // W or BTU/h
  // Elastic supports, point masses and liquids (mitcad#6151).
  QuantityUnit stiffness;        // N/mm or lbf/in
  QuantityUnit stiffnessPerArea; // N/mm³ or lbf/in³
  QuantityUnit mass;             // kg or lb
  QuantityUnit inertia;          // kg·mm² or lb·in²
  QuantityUnit density;          // g/cm³ or lb/in³
};

// The units a design with this length unit ("mm", "in", ...) shows.
Units unitsFor(const QString& lengthUnit);

// A model value in the shown unit, and a shown value in the model's unit.
inline double toShown(double model, const QuantityUnit& unit) { return model / unit.size + unit.offset; }
inline double toModel(double shown, const QuantityUnit& unit) { return (shown - unit.offset) * unit.size; }

// A number with `decimals` decimals in the user's locale, as every length and
// result in MitCad without the locale's thousands separators ("1600.0"), and
// without a minus before a zero.
QString localNumber(double value, int decimals);

// Three significant digits and never an exponent, a number from 100 up with
// every digit before its decimal point: "0.71", "52.2", "1234".
QString threeDigits(double value);

// A panel's start value given in the model's unit ("20"), as a design that
// shows this unit starts it (mitcad#7321): converted and rounded to three
// significant digits ("68" in °F). As given where the units are the same,
// and a text that is no number.
QString startText(const QString& model, const QuantityUnit& unit);
// The same for a panel's field of a quantity (InputDef::withDefaultInUnit):
// from its default and the design's length unit.
std::function<QString(const QString&, const QString&)> startsIn(QuantityUnit Units::* quantity);

// A field's text as Make Default and Repeat keep it for every design, in the
// model's unit, and a kept text as a design that shows `unit` has it in the
// field (InputDef::withKept, mitcad#7325): 22 °C is kept as "22" and is
// "71.6" in °F. An expression in the design's parameters is kept too
// ("load * 2" in lbf as "(load * 2) * 4.4482216152605") and is itself again
// in the unit it was typed in. An empty text stays empty.
QString keptText(const QString& text, const QuantityUnit& unit);
QString textFromKept(const QString& kept, const QuantityUnit& unit);

// The text of a field whose unit another input just changed from `before` to
// `now` (a stiffness per area): a field still at its start (`made`, its made
// default as kept, or `builtIn`, startText's; empty: none) starts in the new
// unit too, anything else stays as typed.
QString startInOtherUnit(const QString& text, const QString& made, const QString& builtIn,
                         const QuantityUnit& before, const QuantityUnit& now);

// The unit the legend of a study's results shows a quantity in ("von_mises"
// in MPa or psi); without a name for one that has none (a safety factor, a
// strain).
QuantityUnit legendUnit(const QString& quantity, const Units& units);

// A number and its unit as a person reads them, kept on one line by a
// no-break space: "12.3 g", "20 %"; none before a degree sign standing
// alone ("5°"), the number alone without a unit.
QString withUnit(const QString& number, const QString& unit);
// A translated size whose unit each language writes its own way, "12 s" or
// "1 h 20 min", kept on one line the same way: every space of it becomes a
// no-break space.
QString keptTogether(QString size);

// The results mesh's values, lowest and highest and unit (mm, MPa, °C or
// W/m², as the simulation_field query gives them) in the units, with the value
// that stands for itself and more; its points
// stay in the model's millimetres (they are drawn, not read).
void showInUnits(ResultsMesh& mesh, const Units& units);

} // namespace mitcad::simulate
