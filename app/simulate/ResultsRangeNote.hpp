// SPDX-License-Identifier: MIT
// The Results panel's note on the shown range (mitcad#7146, app/COMMANDS.md
// "Simulate: Hide Mesh, and which way the Traffic Palette runs"): the lowest
// and the highest value with their colors, whether the results are out of date, and
// the values nothing drawn shows. Each line is one or two whole sentences of
// the catalogs, looked up as one text, with places for values with their
// units only. Plain Qt Core.
#pragma once

#include <QString>

namespace mitcad::simulate {

struct ResultsMesh; // SimulationResults.hpp

// "Lowest 0 MPa (blue) to highest 61.8 MPa (violet); deformation ×12.5", the
// deformation left out where the bodies are drawn as they are; on a line of
// its own "Out of date: the design changed" when the results are not
// `current`; and "The surface does not show the highest value inside, 70 MPa.
// Turn on Section to see it." for what the colors do not reach.
QString resultsRangeNote(const ResultsMesh& mesh, bool current);

} // namespace mitcad::simulate
