// SPDX-License-Identifier: MIT
#pragma once

// Blend Surface's two sides, each one body's edges (mitcad#3822, GitHub
// mitcad/Mitcad#1321, app/COMMANDS.md "Surface Loft and Blend Surface between
// two lugs"): a side whose fields hold several bodies' is refused naming the
// field to correct, and edges of two bodies selected before the command go
// to First Edges and Second Edges, a body each in pick order. Read by the
// unit test blend_sides.

#include <QString>
#include <QStringList>

#include "../framework/Command.hpp"

namespace mitcad::cmd {

// The bodies (owners) of a selection in the order they were first picked.
QStringList blendBodiesOf(const Selection& items);

// Whether one side of the blend, the inputs "<prefix>_edges" and
// "<prefix>_open_faces" (`prefix` "from" for First, "to" for Second), holds
// one body's edges and faces; false with `result` the failure naming the
// field to correct otherwise.
bool blendSideOfOneBody(const CommandState& state, const QString& prefix, Built& result);

// A selection made before the command: the edges went to First Edges,
// which takes any number. When they are of exactly two bodies and Second
// Edges is empty, those of the body picked second move to Second Edges.
// With one body, or three or more, the fields stay as they are.
void splitBlendPreselection(CommandState& state);

} // namespace mitcad::cmd
