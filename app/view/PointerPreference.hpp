// SPDX-License-Identifier: MIT
#pragma once

// Preferences › Display › High-contrast pointer (mitcad#3368): the 3D
// view's pointer easier to see, off by default. On, the view's idle arrow
// is the high-contrast arrow and a sketch tool's precision cross its
// high-contrast form, with the same hot spots (framework/Cursors.hpp,
// OcctViewer::setHighContrastPointer); the pointer outside the view, the
// hand and the move cursor stay the system's. A setting of the user's,
// kept in the application's settings ("view/highContrastPointer").
// Changing it changes the pointer of every open window at once
// (PointerNotifier::changed).

#include <QObject>

namespace mitcad {

// The saved choice (QSettings of the application): off when none is kept.
bool savedHighContrastPointer();

// Saves the choice and tells PointerNotifier; false when it was already
// so.
bool saveHighContrastPointer(bool on);

// Tells the windows that the choice changed (saveHighContrastPointer), so
// that their views show the pointer it asks for.
class PointerNotifier : public QObject {
  Q_OBJECT

public:
  static PointerNotifier& instance();

signals:
  void changed(bool highContrast);
};

} // namespace mitcad
