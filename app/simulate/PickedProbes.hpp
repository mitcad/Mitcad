// SPDX-License-Identifier: MIT
// The probes a Results panel picks on the bodies (mitcad#3881; app/COMMANDS.md
// "The Simulate workspace: glyphs, probes and sections"), shared by Results
// and Vibration Results (mitcad#6852). A panel's state holds them as the object
// "probes": `kept`, those the study keeps, and `picked`, those picked in the
// panel; its check "clear_probes" leaves the kept ones out.
// MainWindow::keepSimulationProbes puts them into the study at OK. And the
// path both Results and External Flow Results pick (mitcad#8145,
// app/command-notes/simulate-airflow-curves.md): its row "path" and the note
// with its chart.
#pragma once

#include <QJsonArray>
#include <QJsonObject>
#include <QString>

#include "../framework/Command.hpp"
#include "PathCurve.hpp"

namespace mitcad::simulate {

// The study's kept probes unless Clear Probes is on, then those picked in
// the panel.
QJsonArray shownProbes(const CommandState& state);

// A new probe's name: P1, P2, … the first no kept or picked one has.
QString nextProbeName(const QJsonObject& probes);

// The Path row. It stands after the probes' row: a panel's first selection row
// takes the clicks when it opens, and a click on a body is a probe.
InputDef pathInput();

// The path's edges and sketch curves as `simulation_path_curve` takes them, in
// the order they were picked, and the picks of such a list.
QJsonArray pathItems(const Selection& picks);
Selection pathPicks(const QJsonArray& items);

// A chart as its row shows it; what refused its query ("refused" in the answer)
// as a warning.
InputNote curveNote(const ResultCurve& curve, const QJsonObject& answer);

} // namespace mitcad::simulate
