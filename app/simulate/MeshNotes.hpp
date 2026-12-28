// SPDX-License-Identifier: MIT
// What a study's mesh, its refinement and its time steps say of the results
// in the Results panel (mitcad#sim-mend-mesh): the mesh convergence's
// history and the lines beside it, and the warnings of the
// simulation_results answer (`mesh.warnings`,
// `thermal.over_time.warnings`) in the interface's language. Plain Qt Core.
#pragma once

#include "SimulationUnits.hpp"

#include <QJsonObject>
#include <QString>
#include <QStringList>

namespace mitcad::simulate {

// The note of a solve with mesh convergence (the answer's `convergence`):
// whether the watched value settled, each mesh's elements and the value in
// `units` with its change, then convergenceDetails. A number and its unit
// are kept on one line (withUnit); the elements and the meshes are counted
// in the language's plural forms (%n).
QString convergenceNote(const QJsonObject& history, const Units& units);

// Of the answer's `convergence`: the load case its values are of, when the
// study has several, and about how much still finer meshes would change the
// value, when that is known and not next to nothing.
QStringList convergenceDetails(const QJsonObject& history);

// What to do about a refinement that ended without settling: why no finer
// mesh could be solved, or that the mesh stayed as it was where the value
// is read. Empty when there is nothing to say.
QString convergenceWarning(const QJsonObject& history);

// Of the answer's `solver`: that the CPU solved the study because it did not
// fit in the GPU's memory (`fallback`, mitcad#7295). Empty when it did, or
// when no GPU was tried.
QString fallbackNote(const QJsonObject& solver);

// The answer's `mesh.warnings`, a line each.
QString meshWarnings(const QJsonObject& results);

// The answer's `thermal.over_time.warnings`, a line each.
QString timeStepWarnings(const QJsonObject& overTime);

} // namespace mitcad::simulate
