// SPDX-License-Identifier: MIT
#pragma once

// The orientation cube's place in the 3D view (mitcad#3347, GitHub
// mitcad/Mitcad#1117; docs/ui-conventions.md "The orientation cube's
// corner"): the cube's corner (the cube with its Home button and its turn
// arrows, OcctViewer::cubeAreaSize() square) can be dragged anywhere in the
// view by its handle or with Space held, and its place is remembered for the
// application.
//
// A place is an anchor corner of the view's free area plus an offset in
// device-independent pixels from that corner's two edges to the corner's
// square. The default, the upper right with offset 0, 0, is the place the
// layouts always gave the cube. A place is saved as "<anchor> <dx> <dy>"
// ("top-right 0 0") in `view/cubePlace`; a missing or unreadable value is
// the default. saveCubePlace tells CubePlaceNotifier, which every 3D view
// follows at once.
//
// The functions here are pure (plain Qt Core, no widgets): each layout pass
// resolves the saved place against the free area and the cards over the
// view (resolveCubePlace), a drag snaps the square to the free area's edges
// (snapCubeSquare), and the drop turns the square into a place again
// (cubePlaceOf). Read by the unit test cube_place.

#include <vector>

#include <QObject>
#include <QRect>
#include <QRectF>
#include <QString>
#include <Qt>

namespace mitcad {

enum class CubeAnchor { TopLeft, TopRight, BottomLeft, BottomRight };

struct CubePlace {
  CubeAnchor anchor = CubeAnchor::TopRight;
  int dx = 0; // from the anchor's left or right edge, inwards
  int dy = 0; // from the anchor's top or bottom edge, inwards
  bool isDefault() const { return anchor == CubeAnchor::TopRight && dx == 0 && dy == 0; }
  bool operator==(const CubePlace& other) const {
    return anchor == other.anchor && dx == other.dx && dy == other.dy;
  }
  bool operator!=(const CubePlace& other) const { return !(*this == other); }
};

// "top-left", "top-right", "bottom-left", "bottom-right".
QString cubeAnchorName(CubeAnchor anchor);
// The anchor of a name above; false for any other text.
bool cubeAnchorFromName(const QString& name, CubeAnchor& anchor);
// "top-right 0 0", as saved.
QString cubePlaceText(const CubePlace& place);
// A saved text read back; the default for a missing or unreadable one (an
// unknown anchor, a missing or negative offset, more parts).
CubePlace cubePlaceFromText(const QString& text);

// The square `size` wide and high at `place` measured from the anchor
// corner of `room` (the free area), not clamped.
QRect cubeSquareAt(const CubePlace& place, const QRect& room, int size);

// The place of a square dropped in `room`: the anchor corner nearest to the
// square's middle, and the offset from that corner's edges (at least 0).
CubePlace cubePlaceOf(const QRect& square, const QRect& room);

// A card the cube's corner keeps off (the Browser column, the upper right
// cards, the navigation bar, the message band, the sketch's badge), by its
// name for the log, in the same coordinates as the free area.
struct CubeCard {
  QString name;
  QRect rect;
};

// Where the corner shows for one layout pass.
struct CubePlacement {
  QRect square;
  bool clamped = false; // moved inside the free area
  QString movedOff;     // the card it was moved off (empty: none)
  bool noRoom = false;  // no free place fits: `fallback` is shown
};

// The square shown for `place` (`size` square) in `room`, the free area:
// measured from the anchor corner, clamped inside it, and moved off any card it
// would overlap by the shortest way that keeps it in the free area. Where
// the free area is smaller than the square, or every place in it overlaps
// a card, `fallback` (the default place's square) with noRoom. The saved
// place is never changed by this: a clamped or moved square goes back as
// soon as there is room.
CubePlacement resolveCubePlace(const CubePlace& place, const QRect& room, const std::vector<CubeCard>& cards,
                               int size, const QRect& fallback);

// A square dragged in `room`, the free area: kept inside it, and flush with
// an edge of it that it comes within `reach` pixels of (two edges: that
// corner). `edges` names the edges it is flush with (the lines shown while
// dragging).
struct CubeSnap {
  QRect square;
  Qt::Edges edges;
};
CubeSnap snapCubeSquare(const QRect& square, const QRect& room, int reach);

// One step of the keyboard on the focused handle (mitcad#3453): `square`
// (the corner as it shows) moved by `step`, kept inside `room`, the free
// area, and the place where it lands (cubePlaceOf). At the free area's edge
// the step leaves the square there; in a free area smaller than the square
// the place of the square as it is.
CubePlace steppedCubePlace(const QRect& square, const QRect& room, const QPoint& step);

// The largest part of `area` that `cube` leaves free: above, below, left or
// right of it (OcctViewer::showInFreeArea and panClearOfCards with a moved
// cube); `area` itself when the cube is not in it.
QRectF largestPartBeside(const QRectF& area, const QRectF& cube);

// The saved place (`view/cubePlace`, QSettings of the application).
QString cubePlaceKey();
CubePlace savedCubePlace();
// Saves the place and tells CubePlaceNotifier; false when it was already
// so.
bool saveCubePlace(const CubePlace& place);

// Tells every 3D view that the saved place changed (a drop, Reset Cube
// Position, Restore Defaults, a settings import).
class CubePlaceNotifier : public QObject {
  Q_OBJECT

public:
  static CubePlaceNotifier& instance();

signals:
  void cubePlaceChanged();
};

} // namespace mitcad
