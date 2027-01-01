// SPDX-License-Identifier: MIT
// The flow studies' shared logic (mitcad#6074, mitcad#6075, mitcad#6076,
// mitcad#6077, mitcad#6123; app/COMMANDS.md "The Simulate workspace: flow
// studies"): the six kinds (aerodynamics, propeller, wind_turbine, fan, pump, airflow), the
// names and the shown units of their numbers and curves, and the answers of
// `simulation_comparison` and `simulation_range` as one table and one
// chart. Plain Qt Core, read by the unit test flow_study.
//
// How a kind's own code uses the shared base, in its own files:
//   1. MainWindow::addFlowStudyKind (FlowStudyPanels.hpp) registers the
//      kind's hooks once, from its registerSimulate…Commands: how its
//      results are drawn, and what its solve's progress and end say.
//   2. MainWindow::flowResultsCommand makes its Results panel: the kind's
//      own inputs, then the numbers, one chart at a time, Design parameters
//      and Keep Result.
//   3. MainWindow::flowParameterInputs is the Design parameters section for
//      any other panel of the kind (its operating point, its sliders).
//   4. What the view shows beside or instead of colored bodies (arrows,
//      lines, marked points) is ResultsMesh::scene (FlowScene.hpp).
#pragma once

#include <vector>

#include <QJsonArray>
#include <QJsonObject>
#include <QString>
#include <QStringList>

#include "../framework/NoteChart.hpp"
#include "../framework/NoteTable.hpp"
#include "SimulationUnits.hpp"

namespace mitcad::simulate {

// Whether a study's `kind` is one of the six flow studies: they have no
// finite element mesh, materials' stresses, supports or loads, list the
// design's parameters and keep results.
bool isFlowKind(const QString& kind);
// Whether a new study of `kind` with no bodies picked takes a shown body: a
// flow study every one, mesh bodies too (mitcad#6074), and a wing that is
// its structure's `reference`, as the air flows round it. In any other study
// the structure stands in that wing's place (mitcad#7196).
bool takesUnpicked(const QString& kind, bool mesh, bool reference);
// The kinds in their tabs' order: aerodynamics, propeller, wind_turbine, fan, pump,
// airflow.
const QStringList& flowKinds();
// Whether a study lists the design's parameters, runs a range of them and
// keeps results: a flow study, and a loudspeaker study (mitcad#7998) and a
// static study (mitcad#8144), which are no flow studies otherwise.
bool listsParameters(const QString& kind);
// Whether a design parameter's change solves the study again at once: all
// but the airflow, whose solve takes minutes (Solve starts it).
bool solvesAtOnce(const QString& kind);

// What a design parameter is by its unit's name, as the `parameters` query
// gives it ("mm", "in", "deg", "" for a plain number): which value field it
// takes. Any other unit ("mm^2", "Text") has none.
enum class ParameterKind { Length, Angle, Number, None };
ParameterKind parameterKind(const QString& unit);

// The unit a value of the model's unit is shown in: N, N·m, W, W/m, m/s, mm,
// mm², m³/h, m (a head), bar, kg, Pa and °C as they are in a metric design;
// lbf, lbf·ft, hp, hp/ft, ft/s, in, in², gpm, ft, psi, lb, psi and °F in an inch
// one. A unit without a counterpart (°, Hz, %, none) stays. A pump's power
// is in kW in a metric design: `kind` decides it.
QuantityUnit flowUnit(const QString& unit, const Units& units, const QString& kind = QString());

// A number's, a curve's or a setting's name in words, translated:
// "shaft_power" is "Shaft power". An unknown one with its underscores as
// spaces. `kind` decides where a name means different things: "over" for the
// quantity a chart runs over (a pump's any flow, not its best one).
QString flowName(const QString& name, const QString& kind = QString());

// "12.3 N", "0.71": three significant digits, or as many as the whole
// number has ("2950 rpm"), in the shown unit. A share the API gives from 0
// to 1 as an efficiency is shown in percent.
QString flowText(const QString& name, double value, const QString& unit, const Units& units,
                 const QString& kind = QString());

// A curve one can choose: its key in the choice ("thrust|flight_speed") and
// its label ("Thrust", or "Drag (Speed)" where the curves run over different
// quantities).
struct FlowCurveChoice {
  QString key;
  QString label;
};

// The answer of `simulation_comparison` or of `simulation_range`: a row for
// each result (a kept one, the present one, a step of a range), and the
// columns with a value for each row.
class FlowComparison {
public:
  FlowComparison() = default;
  // `kind`: the study's, which a range's answer does not tell.
  explicit FlowComparison(const QJsonObject& answer, const QString& kind = QString());

  bool isEmpty() const { return m_rows.isEmpty(); }
  int rows() const { return static_cast<int>(m_rows.size()); }
  // The row of the present result, -1 when it is not current; the present
  // state in the query's word ("none", "running", "out_of_date", "current";
  // empty for a range).
  int presentRow() const;
  QString present() const { return m_present; }
  // A row's heading: the kept result's name, "Now" for the present result,
  // a range's step by its values ("120 mm", "120 mm, 2").
  QString rowName(int row) const;
  // Why a range's step has no result, in words; empty when it has one.
  QString rowFailure(int row) const;

  // A named number of a row in the model's unit; NaN without one.
  double number(const QString& name, int row) const;
  // The names of the numbers the rows have, in the model's order.
  QStringList numberNames() const;
  // A row's numbers, each a name and its text in the shown unit; two that
  // are the ends of a range (npsh_low, npsh_high) on one line: "NPSH", "1.4
  // to 3.1 m". The table has them so too.
  std::vector<QStringList> numberLines(int row, const Units& units) const;

  // The rows side by side: a column for each, a line for each parameter,
  // each setting that differs (marked) and each number. A failed step's
  // cells say "–". `best`: the row marked as the best (-1: none).
  NoteTable table(const Units& units, int best = -1) const;
  // The settings that differ between the rows, in words, translated.
  QStringList differingSettings() const;
  // The rows' warnings, each once, in the model's words.
  QStringList warnings() const;

  // The curves the rows have, one chart each. A range whose results have none
  // (a static study's, mitcad#8144) has a chart of each number over its first
  // parameter, a line for each value of the second.
  std::vector<FlowCurveChoice> curves() const;
  // The curve `key` of the rows (`only`: that row alone; -1: every row that
  // has it, at most chartRows() of them, the present one always): a series
  // for each, named by its row. An unknown key gives the first curve.
  NoteChart chart(const QString& key, const Units& units, int only = -1) const;
  static int chartRows() { return 6; }
  // How many lines all the rows would give a chart, and the second parameter
  // each is a value of; empty where a line is a row.
  int chartLines() const;
  QString overSecond() const;

private:
  NoteChart rangeChart(const QString& key, const Units& units) const;

  QString m_kind;
  QString m_present;
  QJsonArray m_rows;
  QJsonArray m_parameters;
  QJsonArray m_settings;
  QJsonArray m_numbers;
  QJsonArray m_curves;
  QJsonArray m_range; // what a range varies, in the order asked for
};

// The texts of a range (app/command-notes/simulate-range-and-estimate-texts.md):
// each is one whole sentence of the catalogues.
// Its estimate (`simulation_range_estimate`): "5 steps, about 3 s", "5 steps".
QString rangeEstimateText(const QJsonObject& estimate);
// Its count of steps while the study does not list the parameters `added`
// yet: "5 steps. Solve Range also adds Pitch to the study's design
// parameters."
QString rangeAddsText(int steps, const QStringList& added);
// Its progress (SimulationRange::progress), in the status line and in the
// panel: "Solving Propeller1's range: step 2 of 5, about 12 s left".
QString rangeSolvingText(const QString& study, const QJsonObject& progress);
// A duration in words: "less than a second", "12 s", "3 min", "1 h 20 min",
// a number and its unit kept on one line (keptTogether).
QString durationText(double seconds);

} // namespace mitcad::simulate
