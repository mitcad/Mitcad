// SPDX-License-Identifier: MIT
// Hole Selection on Drill (H1b, core/model-api/src/reference/manufacturing.md "CAM: Hole
// Selection on Drill (H1b)"): what the Drill panel says of the holes a
// drilling drills, from cam_holes. Plain Qt Core, so that the app's unit
// tests take it without the window.
#pragma once

#include <functional>
#include <vector>

#include <QJsonObject>
#include <QString>

namespace mitcad::cam {

// The line under Drill's Selection Mode from cam_holes' answer with its
// `drilled`: "3 holes: 1 picked, 2 found, Ø5 and Ø6", "4 holes found: Ø4,
// Ø5 and Ø6" (none picked), "No more holes found: 1 picked, Ø5", "No holes
// found", or the rule's refusal in the interface language, its lengths in
// `unit`, the design's length unit (mitcad#6495). `length` writes a
// diameter (mm) as the design shows lengths.
QString holeSelectionWords(const QJsonObject& answer, const std::function<QString(double)>& length,
                           const QString& unit);

// A hole lit in the view while a Drill panel is open (idea A3): a disc at the
// hole's top, in work coordinates, coloured by
// its group of alike holes; `drilled` when the drilling picks it or its
// Hole Selection adds it.
struct HoleMark {
  double x = 0;
  double y = 0;
  double z = 0;
  double radius = 0;
  int group = 0;
  bool drilled = false;
};

// Every hole of cam_holes' answer that a tool reaches from the setup's
// side (`open` not false), never a boss: its widest step at the top
// (a counterbore's), its group's index in `groups` (0 when in none).
std::vector<HoleMark> holeMarks(const QJsonObject& answer);

} // namespace mitcad::cam
