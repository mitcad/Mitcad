// SPDX-License-Identifier: MIT
#pragma once

// Preferences › Display › Hidden edge style (mitcad#3313, GitHub
// mitcad/Mitcad#825): how Shaded with Hidden Edges and Wireframe with
// Hidden Edges draw the edges behind faces: Wide Dashes, Normal Dashes (the
// default, the look they always had), Close Dashes, or Solid Line in the
// HiddenEdgeSolid colour (view/AnchoredDashes.hpp, HiddenEdgeStyle). Kept
// in the application's settings ("view/hiddenEdgeStyle": "wide", "normal",
// "close" or "solid"). Changing it lays the hidden edges of every open
// window again (HiddenEdgeStyleNotifier::changed,
// OcctViewer::setHiddenEdgeStyle). Drawings' hidden lines do not follow it.

#include <optional>

#include <QObject>
#include <QString>

#include "view/AnchoredDashes.hpp"

namespace mitcad {

// The id kept in the settings and logged, and back; nullopt for another.
QString hiddenEdgeStyleId(HiddenEdgeStyle style);
std::optional<HiddenEdgeStyle> hiddenEdgeStyleFromId(const QString& id);

// The application's choice (QSettings of the application); Normal Dashes
// when none or an unknown one is kept.
HiddenEdgeStyle savedHiddenEdgeStyle();

// Saves the choice and tells HiddenEdgeStyleNotifier; false when it was
// already so.
bool saveHiddenEdgeStyle(HiddenEdgeStyle style);

// Tells the windows that the choice changed (saveHiddenEdgeStyle), so that
// they draw their hidden edges with it.
class HiddenEdgeStyleNotifier : public QObject {
  Q_OBJECT

public:
  static HiddenEdgeStyleNotifier& instance();

signals:
  void changed();
};

} // namespace mitcad
