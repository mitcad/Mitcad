// SPDX-License-Identifier: MIT
// The flow studies' shared panels (mitcad#6074, mitcad#6123; app/COMMANDS.md
// "The Simulate workspace: flow studies"): what a kind tells the main window
// about itself (FlowStudyKind) and about its Results panel (FlowResults).
// MainWindow's members that take them are in FlowStudyPanels.cpp (Results,
// Design Parameters, Keep Result) and FlowStudyCompare.cpp (Compare Results,
// Parameter Range).
//
// The commands every flow study's tab has, all registered here:
//   simulate.new_study, simulate.edit_study, simulate.copy_study (shared
//   with the other tabs), simulate.flow_parameters (Design Parameters),
//   simulate.check, simulate.solve, simulate.cancel, simulate.flow_range
//   (Parameter Range), simulate.keep_result (Keep Result),
//   simulate.compare_results (Compare Results), simulate.hide_results, the
//   report's.
// A kind adds its own: its settings and simulate.<kind>_results.
#pragma once

#include <functional>
#include <vector>

#include <QJsonObject>
#include <QString>
#include <QStringList>

#include "../framework/Command.hpp"
#include "FlowStudy.hpp"

namespace mitcad::simulate {

// A kind of flow study, registered with MainWindow::addFlowStudyKind. A
// fatigue study (mitcad#6150), which is no flow study, is registered the same
// way for its picture, its Results panel and the end of its solve.
struct FlowStudyKind {
  QString kind; // "propeller"
  // Its Results panel's command (flowResultsCommand's id): the Browser's
  // Show Results and a study's report button open it.
  QString resultsCommand;
  // Its settings panel's command (Operating Point, Wind, Aircraft Setup);
  // empty: none.
  QString settingsCommand;
  // Draws the study's results in the view by `display`, what its Results
  // panel's `display` gave last ({} : the kind's default picture), by
  // MainWindow::setSimulationShown. Returns why nothing is drawn, in words;
  // empty when drawn. Called by the panel's preview, the study's eye, a tab
  // change and the end of a solve.
  std::function<QString(const QString& study, const QJsonObject& display)> show;
  // Called while the study is solved, with the solve's progress as JSON,
  // each quarter of a second; true when it said it in the status line
  // itself (an airflow's travel and time left). Unset: the shared line.
  std::function<bool(const QString& study, const QJsonObject& progress)> solving;
  // Called when it is solved, with solve_simulation_study's answer; true
  // when it said the end in the status line itself. Unset: the shared line.
  std::function<bool(const QString& study, const QJsonObject& answer)> solved;
};

// A kind's Results panel for MainWindow::flowResultsCommand. The panel from
// top to bottom: `inputs` (what the view shows), the numbers, one chart at a
// time and the kind's own, the warnings and limits, Design parameters.
struct FlowResults {
  QString kind;
  QString id;      // "simulate.propeller_results"
  QString name;    // "Propeller Results"
  QString tooltip;
  QStringList keywords;
  // The kind's own inputs, first in the panel. With Palette among them
  // (MainWindow::simulationColorScaleInput, mitcad#6725) the panel fills it
  // and puts its key in the display as "colors", which `show` reads with
  // colorScaleOf.
  std::vector<InputDef> inputs;
  // Fills them, after the shared inputs, when the panel opens and again when
  // the study is solved or the design changes. `results` is the
  // simulation_results answer, also kept as state.object("results").
  // `opening` is false when the panel is open already: what the user chose
  // stays.
  std::function<void(CommandState& state, const QJsonObject& results, bool opening)> fill;
  // What the view shows for the inputs, given to FlowStudyKind::show and
  // kept for the study's eye. Unset: {}.
  std::function<QJsonObject(const CommandState& state)> display;
  // Lines under the numbers that are not a number of the comparison ("Casing:
  // one that suits the impeller"); unset: none.
  std::function<QStringList(const QJsonObject& results, const Units& units)> lines;
  // The kind's own charts, under the shared one and over the warnings, which so
  // stand in sight with them (an airflow's section and path, mitcad#8145).
  std::vector<InputDef> charts;
  // The Design parameters section last in the panel. A value changed there is
  // the ordinary parameter edit of the design (one undo step) and solves the
  // study again where solvesAtOnce(kind).
  bool designParameters = true;
};

// What a propeller or an impeller turns about, in an operating point's
// panel: found on the bodies (the default) or picked. `putAxis` fills the
// inputs from the study's axis ({}: found), `axisPicked` says which, and
// `axisMissing` that a pick is still to be made; the picked item's axis is
// MainWindow::itemAxis of the input "axis", else the kept "kept_axis".
InputDef axisFromInput();
InputDef axisPickInput();
bool axisPicked(const CommandState& state);
bool axisMissing(const CommandState& state);
void putAxis(CommandState& state, const QJsonObject& axis);

} // namespace mitcad::simulate
