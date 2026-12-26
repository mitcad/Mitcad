// SPDX-License-Identifier: MIT
// The Weld panel's figure and reference values (mitcad#6571, GitHub
// mitcad/Mitcad#1915; app/COMMANDS.md, "Figures in panels"): the weld's
// section by its Type with the size each field sets, and what follows from
// the fields. Plain Qt Core and Gui, without the model, so that a unit test
// reads it.
#pragma once

#include <QString>

#include "framework/LengthUnits.hpp"
#include "framework/NoteFigure.hpp"
#include "framework/NoteTable.hpp"

namespace mitcad::cmd {

// The section of a weld of `type` ("fillet", "groove", "spot", "stake"); no
// figure for another.
NoteFigure weldFigure(const QString& type);

// What follows from a fillet's legs z1 (up the part) and z2 (along the
// other part) and its penetration s, in mm, in a corner of `corner`
// degrees between the parts' faces: the angles in degrees at the bead's
// toe on the other part (`alpha`) and at its end under the part (`beta`,
// the corner itself without a penetration) between the other part's face
// and the bead's sides, and the throat `a`, from the joint edge square to
// the bead's surface.
struct FilletReference {
  double alpha = 0.0;
  double beta = 0.0;
  double throat = 0.0;
};
FilletReference filletReference(double z1, double z2, double penetration, double corner = 90.0);

// What follows from a groove's depth (mm) and, in the part and the other
// part, its bevels (degrees) and root gaps (mm, mitcad#6702): the angle
// between its sides and how far it opens into each part at the surface from
// the joint, that side's root gap with it.
struct GrooveReference {
  double angle = 0.0;
  double n1 = 0.0;
  double n2 = 0.0;
};
GrooveReference grooveReference(double depth, double beta1, double beta2, double gap1, double gap2);

// The rows the panel shows of them: angles to 0.1°, lengths to 0.1 mm or
// the design's unit as finely; "–" for one a field without a value leaves
// open (NaN).
NoteTable filletReferenceTable(const FilletReference& reference, const LengthFormat& units);
NoteTable grooveReferenceTable(const GrooveReference& reference, const LengthFormat& units);

// Half of a value field's text, for a groove saved with its included angle
// or one root gap: "60 deg" is "30 deg", "2 mm" is "1 mm", an expression
// "a + 10 deg" is "(a + 10 deg) / 2".
QString halfOf(const QString& expression);

} // namespace mitcad::cmd
