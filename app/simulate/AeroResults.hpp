// SPDX-License-Identifier: MIT
// An aerodynamics study's results in the Simulate workspace (mitcad#6073,
// app/COMMANDS.md "The Simulate workspace: Aerodynamics"): the balance and
// the advice in words, the aircraft in any flight as the Results panel's
// sliders give it, the marks of the center of gravity and the neutral
// point, the band of the lift along the span that stands on the wing, and
// the colors by how close each part is to stalling. Read from the answers of
// `simulation_results`, `simulation_air_forces` and `simulation_field`; the
// numbers and the charts are the flow studies' shared ones (FlowStudy.hpp).
// Plain Qt Core, read by the unit test aero_results.
#pragma once

#include <functional>
#include <utility>
#include <vector>

#include <QJsonArray>
#include <QJsonObject>
#include <QString>
#include <QStringList>

#include "FlowScene.hpp"
#include "SimulationUnits.hpp"

namespace mitcad::simulate {

// Turns a message of the model into the user's language
// (framework/ModelMessages.hpp, modelMessage); none: as it is.
using ModelWords = std::function<QString(const QString&)>;

// "Stable: the center of gravity is 24.5 mm in front of the neutral point,
// 13.2 % of the mean chord."; an aircraft that is not stable, or that has no
// mass, says that instead.
QString aeroBalanceLine(const QJsonObject& results, const Units& units);
// Under the numbers of the Results panel: the balance, where the wing
// stalls first, and which weight to move and how far for the wanted
// stability margin, with its note on an uncertain neutral point.
QStringList aeroWordLines(const QJsonObject& results, const Units& units, const ModelWords& words = {});

// The aircraft in a flight: what the sliders give.
struct AeroFlight {
  double speed = 0.0;    // m/s
  double angle = 0.0;    // of attack, degrees
  double sideslip = 0.0; // degrees
  // Each control surface's deflection (degrees) by its name.
  std::vector<std::pair<QString, double>> controls;

  // `speed`, `angle`, `sideslip` and `controls`, as `simulation_air_forces`
  // takes and gives them.
  QJsonObject json() const;
  static AeroFlight of(const QJsonObject& flight);
  // Whether two flights are the same as the sliders show them.
  bool same(const AeroFlight& other) const;
};

// The lines under the sliders: lift, drag and their ratio, the lift in
// weights, the moments about the center of gravity in words ("nose up"),
// and how much lift the part nearest to its stall has left.
QStringList aeroFlightLines(const QJsonObject& forces, const Units& units);

// The marks of the center of gravity and the neutral point, captioned, a
// line between the two ends the neutral point lies between when the section
// data disagree, and where the center of gravity is wanted when the advice
// moves it by a millimeter or more.
void addAeroMarks(FlowScene& scene, const QJsonObject& results);
// The band of the lift along the span of `strips` (an answer's): on each
// surface a line over its strips' middles, as far from them as their lift
// per span, with a line down to each; up from a wing or a tailplane, to the
// right from a fin; the farthest `share` of the whole span away. `axes` are
// the results'. Returns the number of strips drawn.
int addLiftBand(FlowScene& scene, const QJsonArray& strips, const QJsonObject& axes, double share = 0.18);

// The values of `strips` at a field's points: `along` is the field's (three
// numbers a point: two strips and the share of the way between them),
// `quantity` a strip's key. Empty when the two do not belong together.
std::vector<float> valuesAlong(const QJsonArray& along, const QJsonArray& strips, const QString& quantity);
// A field's quantity as a strip names it ("section_lift" is `lift`).
QString stripKey(const QString& quantity);
// The stall margins of a mesh in percent on the fixed scale from 0 (at its
// stall) to 100, so that the colors of two flights compare.
void showStallInPercent(ResultsMesh& mesh);

// The legend's last line: "8 m/s, angle of attack 2.4°".
QString aeroFlightLegend(double speed, double angle, const Units& units);

} // namespace mitcad::simulate
