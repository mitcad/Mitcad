// SPDX-License-Identifier: MIT
// The arrow of a marker that points (mitcad#2048: a construction plane's
// normal, a path's Direction): how it is drawn over the 3D view, the same
// for a command's preview markers (ManipulatorOverlay) and for the normal
// of a selected or hovered construction plane (view/PlaneNormalMarkers.hpp,
// mitcad#6564). It shows a direction and takes no press.
#pragma once

#include <QColor>
#include <QPointF>
#include <QString>

#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>

class QPainter;
class QRectF;

namespace mitcad {

struct Manipulator;

// The arrow's length from the point it starts at to its head's base, pixels.
constexpr double kPointingMarkerLength = 30.0;

// The strokes' colour and that of the halo under them, by the 3D view's
// background (OcctViewer::backgroundDark): dark ink in a light halo on a
// light view, light ink in a dark halo on a dark one, so that the marker
// reads on the background and over the bodies.
QColor pointingMarkerInk(bool backgroundDark);
QColor pointingMarkerHalo(bool backgroundDark);

// The fill of a marker's label box: near white, for the ink of the boxes
// over the view (ColorRole::ViewInk), on any background.
QColor markerBoxFill();
void markerLabelBox(QPainter& painter, const QRectF& box);

// A pointing marker's caption (mitcad#3529: "Plane normal") in the markers'
// label box, beside the dot the arrow starts from on the side away from the
// arrow, so that it never covers the arrow; seen end-on (no arrow), right
// of the ring. With a valid `swatch` (a pick's marker that points,
// mitcad#4350: a joint origin's), the strip of its input's colour at the
// box's left, and further out, clear of the pick's ring (8 px).
void pointerCaption(QPainter& painter, const QPointF& origin, const QPointF& tip, const QString& text,
                    const QColor& swatch = QColor());

// Whether the view sees the direction end-on (within about 15 degrees of the
// view direction): no arrow then, a dot or a cross in a ring.
bool pointingMarkerEndOn(const gp_Dir& way, const gp_Dir& viewDirection);

// One pointing marker on the screen: where it starts, its head's base (the
// start itself when seen end-on; `away` then: it points away from the
// viewer) and its caption (empty: none).
struct PointingMarkerPlace {
  QPointF origin;
  QPointF tip;
  bool away = false;
  QString caption;
};

// A short arrow from a small dot; seen end-on, a dot in a ring towards the
// viewer, a cross in a ring away from it.
void drawPointingMarker(QPainter& painter, const PointingMarkerPlace& place, bool backgroundDark);

// Whether a command's drag arrow already shows the direction `way` at the
// point `at` (PreviewMarker::unlessArrow): it points the same way and `at`
// lies on its line. The line, not the arrow's knob: while a drag's preview
// is on its way the knob is ahead of the previewed point.
bool arrowShowsWay(const Manipulator& manipulator, const gp_Pnt& at, const gp_Dir& way);

} // namespace mitcad
