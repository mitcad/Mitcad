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

// Preferences › Display › Sketch pen pointer (mitcad#3911): the sketch
// editor's idle pen (mitcad#3609), off by default since mitcad#4442 (on
// before). Off, a sketch being created or edited (2D or 3D) shows the
// view's idle arrow instead, in the contrast High-contrast pointer chooses
// (framework/Cursors.hpp, OcctViewer::setSketchPenPointer); a sketch
// tool's pointer (Sketch precision cross), the hand and the move cursor
// are as before. Kept in the application's settings
// ("view/sketchPenPointer"); a change reaches every open window at once
// (PointerNotifier::sketchPenChanged).

// The saved choice: off when none is kept (a user who turned it on keeps
// it).
bool savedSketchPenPointer();

// Saves the choice and tells PointerNotifier; false when it was already
// so.
bool saveSketchPenPointer(bool on);

// Preferences › Display › Sketch precision cross (mitcad#4442): the
// precision cross (mitcad#3) as the pointer of a running sketch tool (2D
// and 3D) and of image calibration, off by default. Off, the view shows
// its idle arrow there too (the system's, or High-contrast pointer's),
// and the sketch overlays draw the tool's badge and the Construction
// badge beside it (paintPointerBadges in framework/Cursors.hpp). Kept in
// the application's settings ("view/sketchPrecisionCross"); a change
// reaches every open window at once (PointerNotifier::sketchCrossChanged).

// The saved choice: off when none is kept.
bool savedSketchPrecisionCross();

// Saves the choice and tells PointerNotifier; false when it was already
// so.
bool saveSketchPrecisionCross(bool on);

// Tells the windows that a choice changed (saveHighContrastPointer,
// saveSketchPenPointer, saveSketchPrecisionCross), so that their views
// show the pointer it asks for.
class PointerNotifier : public QObject {
  Q_OBJECT

public:
  static PointerNotifier& instance();

signals:
  void changed(bool highContrast);
  void sketchPenChanged(bool on);
  void sketchCrossChanged(bool on);
};

} // namespace mitcad
