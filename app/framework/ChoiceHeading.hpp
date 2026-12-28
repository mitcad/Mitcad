// SPDX-License-Identifier: MIT
#pragma once

class QComboBox;

namespace mitcad {

// Makes row `row` of a drop-down's list a heading of the rows after it
// (mitcad#655): small, bold and not selectable, its text in TextSecondary
// (mitcad#7265). The row stays disabled, so that a click, the keys and the
// typed text pass over it, but does not take the disabled text's colour,
// which has under 4.5:1 on the list. The colour is read from the theme each
// time the row is drawn, so a list made before a change of the theme follows
// it. The row's text, value, icon and tooltip stay; nothing happens in a list
// with a model of its own.
void makeChoiceHeading(QComboBox* combo, int row);

} // namespace mitcad
