// SPDX-License-Identifier: MIT
#pragma once

#include <QString>

namespace mitcad {

// The User Guide's section of a command (mitcad#4943), for its panel's
// Help button: the heading of docs/user-guide.md that describes the
// command, by the command's id ("solid.router_edge": "Router Edge"); empty
// when the guide has no section of its own for it, and the button opens the
// guide's start. The table is GuideSections.cpp; the ctest
// repo.guide-sections checks that each heading it names is a heading the
// guide has once (tools/panel-help/check-guide-sections.py).
QString guideSection(const QString& commandId);

} // namespace mitcad
