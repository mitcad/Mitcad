// SPDX-License-Identifier: MIT
// What a study's mesh, its refinement and its time steps say of the results
// in the Results panel (mitcad#sim-mend-mesh): the lines beside the mesh
// convergence's history, and the warnings of the simulation_results answer
// (`mesh.warnings`, `thermal.over_time.warnings`) in the interface's
// language. Plain Qt Core.
#pragma once

#include <QJsonObject>
#include <QStringList>

namespace mitcad::simulate {

// Of the answer's `convergence`: the load case its values are of, when the
// study has several, and about how much still finer meshes would change the
// value, when that is known and not next to nothing.
QStringList convergenceDetails(const QJsonObject& history);

// What to do about a refinement that ended without settling: why no finer
// mesh could be solved, or that the mesh stayed as it was where the value
// is read. Empty when there is nothing to say.
QString convergenceWarning(const QJsonObject& history);

// The answer's `mesh.warnings`, a line each.
QString meshWarnings(const QJsonObject& results);

// The answer's `thermal.over_time.warnings`, a line each.
QString timeStepWarnings(const QJsonObject& overTime);

} // namespace mitcad::simulate
