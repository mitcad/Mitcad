// SPDX-License-Identifier: MIT
#pragma once

class QCheckBox;
class QFormLayout;
class QLabel;
class QWidget;

namespace mitcad {

// A check box's row of a command panel's form whose rows go under their
// labels (mitcad#6893, CommandPanel::applyInputColumns): the box alone
// under its label took two lines and read as belonging to nothing.
//
// `beside`: the row across the form, the box at the fields' left edge with
// the label's text and tooltip as its own (a click there toggles it), the
// label hidden, as an InputDef::textBeside row is. Else the label in the
// labels' column and the box, without a text, in the fields'. `field` is
// the form's field that holds the box; the box, its state, its names and
// whether the row is shown stay. False when the row is so already, or
// `field` is not in `form`.
bool setCheckTextBeside(QFormLayout& form, QLabel& label, QWidget& field, QCheckBox& box, bool beside);

// The width of a check box without a text: what its row needs beside a
// label, the same while the box shows the label's text.
int checkBoxAloneWidth(const QCheckBox& box);

} // namespace mitcad
