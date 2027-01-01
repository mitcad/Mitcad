// SPDX-License-Identifier: MIT
// The Weld panel's figure and reference values (mitcad#6571, GitHub
// mitcad/Mitcad#1915; app/COMMANDS.md, "Figures in panels"): the weld's
// section by its Type with the size each field sets, and what follows from
// the fields. Plain Qt Core and Gui, without the model, so that a unit test
// reads it.
#pragma once

#include <optional>

#include <QString>

#include "framework/LengthUnits.hpp"
#include "framework/NoteFigure.hpp"
#include "framework/NoteTable.hpp"

namespace mitcad::cmd {

// The section of a weld of `type` ("fillet", "groove", "spot", "stake"); no
// figure for another. A fillet's and a groove's face bulges as its `contour`
// ("convex", "concave"; straight for another), and its gap is part of the
// bead when `filled` (mitcad#8210).
NoteFigure weldFigure(const QString& type, const QString& contour = QString(), bool filled = true);

// What follows from a fillet's legs z1 (up the part) and z2 (along the
// other part) and its penetration s, in mm, in a corner of `corner`
// degrees between the parts' faces: the angles in degrees at the bead's
// toe on the other part (`alpha`) and at its end under the part (`beta`,
// the corner itself without a penetration) between the other part's face
// and the bead's sides, and the throat `a`, from the joint edge square to
// the bead's surface. The bevel ends `bevelHeight` up the part (c; none: at
// the top of z1; 0: no bevel, so that `beta` is the corner), and the surface
// bulges by `rise` (h, less than 0 into the bead; mitcad#8210): `a` is then
// from the joint edge to its nearest place.
struct FilletReference {
  double alpha = 0.0;
  double beta = 0.0;
  double throat = 0.0;
  double rise = 0.0;
};
FilletReference filletReference(double z1, double z2, double penetration, double corner = 90.0,
                                std::optional<double> bevelHeight = std::nullopt, double rise = 0.0);

// What follows from a groove's depth (mm) and, in the part and the other
// part, its bevels (degrees) and root gaps (mm, mitcad#6702): the angle
// between its sides and how far it opens into each part at the surface from
// the joint, that side's root gap with it; and the bead's width there (e),
// with the `overlap` of its cap on each side (c), which rises by `rise` (h;
// mitcad#8210).
struct GrooveReference {
  double angle = 0.0;
  double n1 = 0.0;
  double n2 = 0.0;
  double width = 0.0;
  double rise = 0.0;
};
GrooveReference grooveReference(double depth, double beta1, double beta2, double gap1, double gap2,
                                double overlap = 0.0, double rise = 0.0);

// The rows the panel shows of them, with the contour the bead's face has:
// angles to 0.1°, lengths to 0.1 mm or
// the design's unit as finely; "–" for one a field without a value leaves
// open (NaN).
NoteTable filletReferenceTable(const FilletReference& reference, const LengthFormat& units);
NoteTable grooveReferenceTable(const GrooveReference& reference, const LengthFormat& units);

// Half of a value field's text, for a groove saved with its included angle
// or one root gap: "60 deg" is "30 deg", "2 mm" is "1 mm", an expression
// "a + 10 deg" is "(a + 10 deg) / 2".
QString halfOf(const QString& expression);

} // namespace mitcad::cmd
