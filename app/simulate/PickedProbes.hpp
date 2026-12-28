// SPDX-License-Identifier: MIT
// The probes a Results panel picks on the bodies (mitcad#3881; app/COMMANDS.md
// "The Simulate workspace: glyphs, probes and sections"), shared by Results
// and Vibration Results (mitcad#6852). A panel's state holds them as the object
// "probes": `kept`, those the study keeps, and `picked`, those picked in the
// panel; its check "clear_probes" leaves the kept ones out.
// MainWindow::keepSimulationProbes puts them into the study at OK.
#pragma once

#include <QJsonArray>
#include <QJsonObject>
#include <QString>

#include "../framework/Command.hpp"

namespace mitcad::simulate {

// The study's kept probes unless Clear Probes is on, then those picked in
// the panel.
QJsonArray shownProbes(const CommandState& state);

// A new probe's name: P1, P2, … the first no kept or picked one has.
QString nextProbeName(const QJsonObject& probes);

} // namespace mitcad::simulate
