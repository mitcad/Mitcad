// SPDX-License-Identifier: MIT
// The target Lightest in the panels (mitcad#6645,
// app/command-notes/simulate-lightest.md): the rows Topology Settings and
// Optimize Infill share while Target is Lightest (Minimum Safety Factor,
// needed, and Largest Displacement, empty for no limit), read from a study's
// `topology` or `infill` part, checked and written back in one place.
#pragma once

#include <functional>

#include <QJsonObject>
#include <QPair>
#include <QString>
#include <QVector>

#include "../framework/Command.hpp"

namespace mitcad::simulate {

// Target's choice Lightest: its value, which is also the parts' `target`,
// and its tooltip.
QString lightestTarget();
QPair<QString, QString> lightestChoice();

// Whether a part of a study (`topology`, `infill`) has the target Lightest.
bool isLightest(const QJsonObject& part);

// The two rows, shown while `shown` holds.
QVector<InputDef> lightestInputs(const std::function<bool(const CommandState&)>& shown);

// The part's two values into the rows, when its target is Lightest.
void readLightest(CommandState& state, const QJsonObject& part);

// Why the rows do not do, with the row it is about; an empty built when they
// do. The model says the rest in words.
Built checkLightest(const CommandState& state);

// The rows into the part, with its target.
void writeLightest(const CommandState& state, QJsonObject& part);

} // namespace mitcad::simulate
