// SPDX-License-Identifier: MIT
#pragma once

// Which widgets are a command's panel for Command panel icon size
// (mitcad#7665, framework/UiSizes.hpp), the size chosen for the icons of a
// command's panel alone:
//   - CommandPanel marks itself (markPanelIcons), and a part of it that takes
//     its icons before it is in the panel is marked too: a value field, a
//     note's row, the options' form of a tool card.
//   - The code's own icon sizes in such a part go through
//     iconSizeIn(widget, px); the icons Qt's style sizes (a drop-down's, a
//     text field's buttons, a push button's) follow through IconSizeStyle,
//     which asks inCommandPanel.
//   - A color swatch in the panel is marked false: it stays at Icon size, as
//     do artwork previews, whose code keeps uiIconSize.
// While no size is chosen nothing is looked up: the panel is at Icon size.

#include <QComboBox>
#include <QVariant>
#include <QWidget>

#include "UiSizes.hpp"

namespace mitcad {

inline constexpr char kPanelIconsProperty[] = "commandPanelIcons";

inline void markPanelIcons(QWidget* widget, bool panel = true) { widget->setProperty(kPanelIconsProperty, panel); }

// Whether `widget`'s icons are at Command panel icon size: the nearest mark
// of it and the widgets it is in says so. A window of its own (a menu, a
// dialog, a picker) is not the panel; a drop-down's list goes with its
// drop-down.
inline bool inCommandPanel(const QWidget* widget) {
  if (!panelIconSizeChosen()) {
    return false;
  }
  for (; widget != nullptr; widget = widget->parentWidget()) {
    if (const QVariant mark = widget->property(kPanelIconsProperty); mark.isValid()) {
      return mark.toBool();
    }
    if (widget->isWindow() && qobject_cast<const QComboBox*>(widget->parentWidget()) == nullptr) {
      return false;
    }
  }
  return false;
}

// The percent of the icons in `widget`, and a fixed icon size of the code
// there.
inline int iconPercentIn(const QWidget* widget) {
  return inCommandPanel(widget) ? panelIconPercent() : ui_sizes_detail::iconPercent;
}
inline int iconSizeIn(const QWidget* widget, int pixels) {
  return ui_sizes_detail::atPercent(pixels, iconPercentIn(widget));
}
inline QSize iconSizeIn(const QWidget* widget, int width, int height) {
  return QSize(iconSizeIn(widget, width), iconSizeIn(widget, height));
}

} // namespace mitcad
