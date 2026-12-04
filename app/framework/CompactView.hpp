// SPDX-License-Identifier: MIT
#pragma once

// Preferences › Display › Compact view (mitcad#3093, GitHub
// mitcad/Mitcad#916): off by default, the Floating layout places the
// orientation cube below the toolbar panel at the view's upper right. On,
// the command search field moves left in the panel's tab row and the cube
// takes the panel's upper right corner beside the tabs, when the tab row
// has room for the search left of the cube (nestCube in CubeNest.hpp). The
// Docked layout ignores it, and Preferences' tooltip says so there
// (mitcad#3290). Kept in the application's settings
// (`view/compactView`, a bool; no key is off) and applied at once:
// saveCompactView tells CompactViewNotifier, which every window's Floating
// layout follows (FloatingLayout::setCompactCorner). Plain Qt Core.

#include <QObject>
#include <QString>

namespace mitcad {

QString compactViewKey();
// The saved choice; off without one.
bool savedCompactView();
// Saves it at once and tells CompactViewNotifier; false when it was
// already so.
bool saveCompactView(bool on);

// Tells the Floating layout of every window that the choice changed
// (saveCompactView, from Preferences, Restore Defaults or an import of the
// settings).
class CompactViewNotifier : public QObject {
  Q_OBJECT

public:
  static CompactViewNotifier& instance();

signals:
  void compactViewChanged(bool on);
};

} // namespace mitcad
