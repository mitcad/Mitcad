// SPDX-License-Identifier: MIT
// The status line of a running solve after its meshing (mitcad#6951,
// app/command-notes/solve-status-line.md): the solver's stage with its
// percent, a topology study's iteration and the time a study over time has
// reached. Each line is one whole sentence of the catalogues, with places for
// names, numbers and values with their units only. The lines of the other
// loops stand beside their results' words:
// loopSolvingText (NonlinearSteps.hpp), infillSolvingText (InfillResults.hpp),
// airflowSolvingText (AirflowResults.hpp) and solveMeshingText
// (MeshingText.hpp). Plain Qt Core; read by the unit test solving_text.
#pragma once

#include <QString>

namespace mitcad::simulate {

// "Solving Bracket: factorizing 40%", by the model's name of the stage; one it
// does not know is the last, the stresses.
QString stageSolvingText(const QString& study, const QString& stage, int percent);

// "Solving Topology1: iteration 12, compliance 1230 N·mm, volume 35.2 %", the
// compliance and the volume with their units.
QString topologySolvingText(const QString& study, int iteration, const QString& compliance, const QString& volume);

// "Solving Thermal1: 12.5 min of 30 min": the time reached and the study's
// end, with their units.
QString timeSolvingText(const QString& study, const QString& reached, const QString& end);

} // namespace mitcad::simulate
