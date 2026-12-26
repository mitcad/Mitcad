// SPDX-License-Identifier: MIT
// How far a study's meshing is, in the status line's words (mitcad#6747,
// app/COMMANDS.md "The Simulate workspace: how far a meshing is"): the body
// under way with what the mesher does to it, for Generate Mesh and for a
// solve's meshing. A percent, the bodies done, is shown only once one of
// several is: a study of one body would show 0 % until its end. Plain Qt
// Core; read by the unit test meshing_text.
#pragma once

#include <QJsonObject>
#include <QString>

namespace mitcad::simulate {

// About how many elements a mesh will have, when that is a lot.
struct MeshSize {
  double elements = 0.0;
  bool atLeast = false; // counting stopped there, or only the bodies' volume is known yet
};

// A mesh of more elements than this takes minutes: its size is named while
// it is made.
constexpr double kLargeMesh = 500000.0;

// A count as an estimate is read: two digits that count.
QString aboutCount(double count);

// Generate Mesh's status line: "Meshing Bracket…", "Meshing Bracket, about
// 1,200,000 elements…" for a large mesh, and once a body is being meshed what
// is done to it: "Meshing Bracket: Body1, filling the volume…", "Meshing
// Bracket: 40%, Lid, refining the elements, round 3…". `progress` is the
// model's, with bodies, done, body, step and round.
QString meshingText(const QString& study, const MeshSize& size, const QJsonObject& progress);

// The status line of a solve that is meshing: "Solving Bracket: meshing
// Body1, filling the volume…".
QString solveMeshingText(const QString& study, const QJsonObject& progress);

} // namespace mitcad::simulate
