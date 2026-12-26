// SPDX-License-Identifier: MIT
// How many elements a mesh has or will have, in words (mitcad#6951,
// app/COMMANDS.md "The Simulate workspace: load cases, forces by geometry,
// reactions and the mesh before the solve"): Mesh Settings' estimate and the
// message after Generate Mesh. Each is one whole sentence of the catalogues
// with its count in Qt's plural forms, the digits grouped. Plain Qt Core;
// read by the unit test mesh_count_text.
#pragma once

#include <QString>
#include <QtGlobal>

namespace mitcad::simulate {

// Mesh Settings' estimate: "About 1,900 elements", "More than 1,900 elements"
// where counting stopped (`atLeast`), and with "in the first mesh" for a study
// that refines its mesh until the result settles. Rounded to the two digits
// that count.
QString meshEstimateText(double elements, bool atLeast, bool firstMesh);

// After Generate Mesh: "Bracket is meshed: 1,912 elements. Solve uses this
// mesh."
QString meshedText(const QString& study, qint64 elements);

} // namespace mitcad::simulate
