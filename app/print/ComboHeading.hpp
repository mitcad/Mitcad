// SPDX-License-Identifier: MIT
#pragma once

#include <QString>

class QComboBox;

namespace mitcad {

// Adds a heading of the items after it to a drop-down (mitcad#1216: a
// process picker's printer): small, bold, not a choice; its data
// choiceHeadingPrefix() and the title.
void addComboHeading(QComboBox* combo, const QString& title);

} // namespace mitcad
