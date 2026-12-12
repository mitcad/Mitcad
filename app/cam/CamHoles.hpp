// SPDX-License-Identifier: MIT
// Hole Selection on Drill (H1b, core/model-api/src/commands-2.md "CAM: Hole
// Selection on Drill (H1b)"): what the Drill panel says of the holes a
// drilling drills, from cam_holes. Plain Qt Core, so that the app's unit
// tests take it without the window.
#pragma once

#include <functional>

#include <QJsonObject>
#include <QString>

namespace mitcad::cam {

// The line under Drill's Selection Mode from cam_holes' answer with its
// `drilled`: "3 holes: 1 picked, 2 found, Ø5 and Ø6", "4 holes found: Ø4,
// Ø5 and Ø6" (none picked), "No more holes found: 1 picked, Ø5", "No holes
// found", or the rule's refusal. `length` writes a
// diameter (mm) as the design shows lengths.
QString holeSelectionWords(const QJsonObject& answer, const std::function<QString(double)>& length);

} // namespace mitcad::cam
