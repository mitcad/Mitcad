// SPDX-License-Identifier: MIT
#pragma once

// What Sketch Dimension makes of one circle or arc picked by itself
// (mitcad#3213, mitcad#5479): the choice of Preferences › Sketch › Circle
// and arc dimensions and the rule Auto follows. Plain plane geometry on the
// sketch model's data, read by the unit test circle_dimension_choice;
// SketchPreferences.hpp includes it for the setting itself.

#include <vector>

namespace mitcad::sketch {

struct CurveData;
struct ConstraintData;

// "Circle and arc dimensions" (settings "sketch/circleDimension": "auto",
// "radius" or "diameter"), Auto by default.
enum class CircleDimension { Auto, Radius, Diameter };

// Whether a new dimension of one circle (`arc` false) or arc picked by
// itself is a diameter, as `choice` says. Auto gives a circle and a slot's
// end arc (`slotEnd`, see isSlotEnd) a diameter, any other arc a radius;
// Radius and Diameter give every curve that one.
bool circleDimensionIsDiameter(CircleDimension choice, bool arc, bool slotEnd = false);

// Whether `arc` is a slot's end (mitcad#5479): an arc whose sweep is half a
// turn and whose both ends join another curve of `curves` tangentially, by
// a tangent (or smooth) constraint of `constraints` between the two or
// tangent within the sketch's default angle tolerance (0.5 degrees) at a
// shared point (the same point, or ends within 0.01 mm). The Slot tool's
// slots of every kind (their end arcs are tangent to two lines, or to two
// concentric arcs for an arc slot) and slots drawn by hand from lines and
// tangent arcs, or imported, are; a fillet's arc (not half a turn) and a
// half circle with a free end or closed by a line across it are not.
bool isSlotEnd(const CurveData& arc, const std::vector<CurveData>& curves,
               const std::vector<ConstraintData>& constraints);

} // namespace mitcad::sketch
