// SPDX-License-Identifier: MIT
#pragma once

// The pointer of the sketch tools (mitcad#3): a slim precision cross that
// Mitcad draws itself, so that it looks the same on every platform and
// cursor theme (the system's crosshair can be large enough to hide what is
// drawn).

#include <QCursor>
#include <QPixmap>
#include <QPoint>
#include <QPointF>
#include <QRect>
#include <QString>

class QPainter;

namespace mitcad {

// Where the parts of a precision cursor are, in device pixels of its
// pixmap.
struct PrecisionCursorLayout {
  QRect gap;    // empty around the hot spot (the pick point stays visible)
  QRect arms;   // the cross with its halo
  QRect badge;  // the tool's icon
  QPoint hotSpot; // in logical pixels
  int size = 0; // the pixmap's width and height
  // The Construction (X) badge (mitcad#3652), right of the tool's badge;
  // empty when the layout is not for construction geometry.
  QRect construction;
};

// The layout at device pixel ratio `dpr`, `scale` times the standard size
// (the system's pointer size; see pointerScale): a cross of four 1 px
// arms, 19 x 19 logical pixels with a 5 px gap in the middle, its hot spot
// in the middle; a 12 px badge 10 px right of and below the hot spot.
// 32 x 32 logical pixels at the standard size. With `construction`
// (mitcad#3652) a second 12 px badge 2 px right of the tool's, the picture
// 46 x 46 logical pixels; the cross, its hot spot and the tool's badge stay
// where they are.
PrecisionCursorLayout precisionCursorLayout(qreal dpr, qreal scale = 1.0, bool construction = false);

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
// `construction` (Construction (X) on while the tool's new geometry follows
// it, mitcad#3652): the construction badge (PrecisionCursorLayout's
// `construction`) beside the tool's, an opaque white plate in a dark
// outline with construction geometry's mark, a broken diagonal in the
// construction curves' colour (Preferences › Sketch › Construction curve
// color, the SketchConstruction orange by default, mitcad#4680;
// constructionCurveColor) on a dark rim, so that it reads
// by its shape and its dark edge on light and dark scenes, with either
// High-contrast pointer setting; nothing else of the picture changes.
QPixmap precisionCursorPixmap(const QString& toolIcon, qreal dpr, bool snapping, qreal scale = 1.0,
                              bool highContrast = false, bool construction = false);

// The precision cursor of a sketch tool for a screen of ratio `dpr`, at
// the system's pointer size; cached by tool, ratio, snapping, contrast and
// the construction badge.
QCursor precisionCursor(const QString& toolIcon, qreal dpr, bool snapping = false, bool highContrast = false,
                        bool construction = false);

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

// The sketch editor's idle pointer (mitcad#3609, cloud report #1255): a
// small pen in the 3D view while a sketch is created or edited and no
// sketch tool is active, MitCad's own drawing in the sketch pencil's
// style (docs/ui-conventions.md, 11. Icons): its body in the sketches'
// violet (SketchAccent's light value, #922fc0, the same on every view
// background), its sharpened wood light, its lead and a 1 px outline in
// the precision cross's dark ink (#1b1e23), and a white halo around it
// (white at 85 %, 1 px). `highContrast` (Preferences › Display ›
// High-contrast pointer, mitcad#3368) gives it the high-contrast arrow's
// opaque white halo, 1.5 px, in the same place. The pen points down and to
// the left; its tip is the hot spot, 2 logical pixels in from the
// picture's bottom left corner (2,21 of a 24 x 24 picture at the standard
// size), the same with either contrast. Its layout has the arrow's fields.
using SketchPenLayout = PointerArrowLayout;
SketchPenLayout sketchPenLayout(qreal dpr, qreal scale = 1.0);
// The pen's picture at device pixel ratio `dpr` (drawn at that ratio).
QPixmap sketchPenPixmap(qreal dpr, qreal scale = 1.0, bool highContrast = false);
// The pen as a cursor for a screen of ratio `dpr`, at the system's pointer
// size; cached by ratio and contrast.
QCursor sketchPenCursor(qreal dpr, bool highContrast = false);

// What the 3D view shows its pointer for (OcctViewer::updateCursor): a
// sketch tool's input (with its icon and whether the pick snaps), a hand
// over a part taken in hand (the gravity tool, mitcad#1713), the move
// cursor over a body a drag would move (mitcad#150), the High-contrast
// pointer preference (mitcad#3368), and whether a sketch is being created
// or edited (mitcad#3609; OcctViewer::setSketchEditing).
enum class ViewHand { None, Open, Closed };
struct ViewCursorState {
  bool sketchInput = false;
  QString toolIcon;
  bool snapping = false;
  ViewHand hand = ViewHand::None;
  bool drag = false;
  bool highContrast = false;
  bool sketchEditing = false;
  // The sketch tool's next pick makes construction geometry (mitcad#3652):
  // the precision cursor's construction badge.
  bool construction = false;
  // Preferences › Display › Sketch pen pointer (mitcad#3911, off by
  // default since mitcad#4442): on, a sketch being edited shows the pen
  // instead of the idle arrow of the chosen contrast.
  bool sketchPen = false;
  // Preferences › Display › Sketch precision cross (mitcad#4442, off by
  // default): on, a sketch tool shows its precision cross; off, the idle
  // arrow of the chosen contrast (never Qt's CrossCursor), its badges drawn
  // beside it by the sketch overlay (paintPointerBadges).
  bool sketchCross = false;
};
// The 3D view's cursor for `state` on a screen of ratio `dpr`: in a sketch
// tool its precision cursor while `sketchCross` (high-contrast with the
// preference, with the construction badge while `construction`,
// mitcad#3652), without it the arrow below (mitcad#4442); else the hand
// while one is shown, the move cursor over a body a drag would move, in a
// sketch being created or edited the pen (high-contrast with the
// preference; only while `sketchPen`, mitcad#3911), and otherwise the
// arrow: the system's, or with the preference the high-contrast arrow. The
// hand and the move cursor stay the system's.
QCursor viewCursor(const ViewCursorState& state, qreal dpr);

// A sketch tool's badges beside the arrow (mitcad#4442), when Sketch
// precision cross is off: the tool's icon on its light plate and, while
// the tool's next pick makes construction geometry, the Construction
// badge right of it, drawn as the precision cross draws them (the same
// 12 px plates at the standard size, `scale` times larger with a larger
// system pointer). They sit above right of the arrow's hot spot: clear of
// the arrow's picture (which lies below right of its tip, up to 2 times
// the standard size), of the typed value fields and the auto constraints'
// marks (below right), of the inferred constraint glyph (above left) and of
// the 3D sketch's hover text (below right).
struct PointerBadgeLayout {
  // In logical pixels from the hot spot; `construction` empty without it.
  QRect badge;
  QRect construction;
};
PointerBadgeLayout pointerBadgeLayout(qreal scale = 1.0, bool construction = false);
// The badges' picture at device pixel ratio `dpr` (drawn at that ratio),
// its top left at the layout's `badge` top left; a null pixmap when there
// is nothing to show (no known icon and no construction badge).
QPixmap pointerBadgesPixmap(const QString& toolIcon, qreal dpr, qreal scale = 1.0, bool construction = false);
// Paints the badges for the arrow whose hot spot is at `hotSpot` (the
// painter's logical coordinates, the pointer's position over the view) at
// the system's pointer size and the painter's device ratio; cached by
// icon, ratio and the construction badge.
void paintPointerBadges(QPainter& painter, const QPointF& hotSpot, const QString& toolIcon, bool construction);

// The system's pointer size against the standard one, where it can be
// read: XCURSOR_SIZE on Linux (24 standard), the pointer size of Windows'
// accessibility settings (32 standard). Between 1 and 2.
qreal pointerScale();

} // namespace mitcad
