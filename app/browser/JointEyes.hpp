// SPDX-License-Identifier: MIT
#pragma once
// The eyes of joint rows and of Joints folders in the Browser (mitcad#4351,
// GitHub mitcad/Mitcad#1497): the model commands a click on one runs, as one
// undo step. Plain Qt Core, read by the unit test joint_eyes.
#include <QJsonArray>
#include <QString>

#include "DocumentSnapshot.hpp"

namespace mitcad {

// The commands that show (`show`) or hide what an eye draws: a Joints
// folder's of `component` when `joint` is empty, else that joint's (a joint
// or an as-built joint of `component`). The folder shown draws every joint
// in it; hidden, none, the joints' own eyes turned off too. A joint drawn
// by its shown folder is hidden alone: the folder hidden and the folder's
// other joints' own eyes turned on. Empty when nothing changes.
QJsonArray jointEyeCommands(const DocumentSnapshot& snapshot, const QString& component, const QString& joint,
                            bool show);

} // namespace mitcad
