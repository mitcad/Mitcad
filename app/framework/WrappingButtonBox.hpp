// SPDX-License-Identifier: MIT
#pragma once

// A command panel's buttons when there is a third one beside OK and Cancel
// (CommandDef::okThen, mitcad#7113). OK and Cancel stand together at the
// bottom right in the platform's order, where they are in any panel, in the
// same QDialogButtonBox, and the third button before that box on its line:
// never between them, as a second button of OK's role would be on Windows,
// nor where OK stands in a panel without it. Where the panel is too narrow
// for that (the narrowest panel, a long language, a large text size), the
// third button goes to a line of its own above the others, at the same edge,
// so that no text is cut.
//
// The lines are a QLayout's of this widget. A box layout around the widget
// asks for the height at a width from that layout, not from the widget's own
// heightForWidth, which QWidgetItem does not call on a widget with a layout.

#include <QWidget>

class QDialogButtonBox;
class QPushButton;

namespace mitcad {

class WrappingButtonLayout;

class WrappingButtonBox : public QWidget {
public:
  // Takes both: `box` with OK and Cancel, and the third button.
  WrappingButtonBox(QDialogButtonBox* box, QPushButton* third, QWidget* parent = nullptr);

  // Whether the third button has a line of its own at the width there is now.
  bool wrapped() const;

private:
  WrappingButtonLayout* m_lines;
};

} // namespace mitcad
