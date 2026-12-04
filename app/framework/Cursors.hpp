// SPDX-License-Identifier: MIT
#pragma once

// The pointer of the sketch tools (mitcad#3): a slim precision cross that
// Mitcad draws itself, so that it looks the same on every platform and
// cursor theme (the system's crosshair can be large enough to hide what is
// drawn).

#include <QCursor>
#include <QPixmap>
#include <QPoint>
#include <QRect>
#include <QString>

namespace mitcad {

// Where the parts of a precision cursor are, in device pixels of its
// pixmap.
struct PrecisionCursorLayout {
  QRect gap;    // empty around the hot spot (the pick point stays visible)
  QRect arms;   // the cross with its halo
  QRect badge;  // the tool's icon
  QPoint hotSpot; // in logical pixels
  int size = 0; // the pixmap's width and height
};

// The layout at device pixel ratio `dpr`, `scale` times the standard size
// (the system's pointer size; see pointerScale): a cross of four 1 px
// arms, 19 x 19 logical pixels with a 5 px gap in the middle, its hot spot
// in the middle; a 12 px badge 10 px right of and below the hot spot.
// 32 x 32 logical pixels at the standard size.
PrecisionCursorLayout precisionCursorLayout(qreal dpr, qreal scale = 1.0);

// The cursor's picture: dark arms (#1b1e23) with a 1 px light halo
// (white at 85 %), the tool's icon `toolIcon` (an icon of app/icons, drawn
// small on a light plate; none for an empty or unknown name), and, while
// the pick snaps to a point (`snapping`), a hollow 5 px square in the gap.
// Lines are whole device pixels, so they stay sharp at 100, 150 and 200 %.
// `highContrast` (Preferences › Display › High-contrast pointer,
// mitcad#3368): each arm a 1 px core in the accent (Action) inside a dark
// rim and an opaque white halo, 5 px wide, in the same place (the gap, the
// hot spot, the badge and the snap square unchanged), so that it shows on
// light, dark and occupied geometry alike.
QPixmap precisionCursorPixmap(const QString& toolIcon, qreal dpr, bool snapping, qreal scale = 1.0,
                              bool highContrast = false);

// The precision cursor of a sketch tool for a screen of ratio `dpr`, at
// the system's pointer size; cached by tool, ratio, snapping and contrast.
QCursor precisionCursor(const QString& toolIcon, qreal dpr, bool snapping = false, bool highContrast = false);

// The 3D view's high-contrast arrow (Preferences › Display › High-contrast
// pointer, mitcad#3368): a compact arrow (11 x 18 logical pixels at the
// standard size) filled with the accent (Action, its light value on any
// background), a 1 px dark outline (#1b1e23) and a white halo around it,
// so that one of the two edges stands out on light, dark and occupied
// geometry alike. Its tip is the hot spot, 2 logical pixels in from the
// picture's top left corner, which is 24 x 24 logical pixels at the
// standard size.
struct PointerArrowLayout {
  QPoint hotSpot; // in logical pixels
  int size = 0;   // the pixmap's width and height, in device pixels
};
PointerArrowLayout pointerArrowLayout(qreal dpr, qreal scale = 1.0);
// The arrow's picture at device pixel ratio `dpr` (drawn at that ratio,
// so that it is sharp on a high-density screen).
QPixmap pointerArrowPixmap(qreal dpr, qreal scale = 1.0);
// The arrow as a cursor for a screen of ratio `dpr`, at the system's
// pointer size; cached by ratio.
QCursor pointerArrowCursor(qreal dpr);

// What the 3D view shows its pointer for (OcctViewer::updateCursor): a
// sketch tool's input (with its icon and whether the pick snaps), a hand
// over a part taken in hand (the gravity tool, mitcad#1713), the move
// cursor over a body a drag would move (mitcad#150), and the High-contrast
// pointer preference (mitcad#3368).
enum class ViewHand { None, Open, Closed };
struct ViewCursorState {
  bool sketchInput = false;
  QString toolIcon;
  bool snapping = false;
  ViewHand hand = ViewHand::None;
  bool drag = false;
  bool highContrast = false;
};
// The 3D view's cursor for `state` on a screen of ratio `dpr`: in a sketch
// tool its precision cursor (high-contrast with the preference); else the
// hand while one is shown, the move cursor over a body a drag would move,
// and otherwise the arrow: the system's, or with the preference the
// high-contrast arrow. The hand and the move cursor stay the system's.
QCursor viewCursor(const ViewCursorState& state, qreal dpr);

// The system's pointer size against the standard one, where it can be
// read: XCURSOR_SIZE on Linux (24 standard), the pointer size of Windows'
// accessibility settings (32 standard). Between 1 and 2.
qreal pointerScale();

} // namespace mitcad
